[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$Original,
    [Parameter(Mandatory)][string]$Icon,
    [Parameter(Mandatory)][string]$Output,
    [switch]$VerifyOnly
)

$ErrorActionPreference = 'Stop'
$sourcePath = (Resolve-Path -LiteralPath $Original).ProviderPath
$iconPath = (Resolve-Path -LiteralPath $Icon).ProviderPath
$outputPath = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($Output)
if ($sourcePath -ieq $outputPath) { throw 'Use a separate output path for the packaged engine.' }

if (-not ('ViEngineIconResource' -as [type])) {
    Add-Type -TypeDefinition @'
using System;
using System.Collections.Generic;
using System.ComponentModel;
using System.IO;
using System.Runtime.InteropServices;
using System.Text;

public static class ViEngineIconResource
{
    private const int IconImage = 3;
    private const int IconGroup = 14;
    private const int GroupId = 101;
    private const uint DataFileImageResource = 0x22;

    // loading this copy as a resource never runs its code.
    [DllImport("kernel32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
    private static extern IntPtr LoadLibraryEx(string path, IntPtr file, uint flags);
    [DllImport("kernel32.dll", SetLastError = true)]
    private static extern bool FreeLibrary(IntPtr module);
    [DllImport("kernel32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
    private static extern IntPtr FindResourceEx(IntPtr module, IntPtr type, IntPtr name, ushort language);
    [DllImport("kernel32.dll", SetLastError = true)]
    private static extern uint SizeofResource(IntPtr module, IntPtr resource);
    [DllImport("kernel32.dll", SetLastError = true)]
    private static extern IntPtr LoadResource(IntPtr module, IntPtr resource);
    [DllImport("kernel32.dll")]
    private static extern IntPtr LockResource(IntPtr resource);

    private delegate bool TypeVisitor(IntPtr module, IntPtr type, IntPtr state);
    private delegate bool NameVisitor(IntPtr module, IntPtr type, IntPtr name, IntPtr state);
    private delegate bool LanguageVisitor(IntPtr module, IntPtr type, IntPtr name, ushort language, IntPtr state);

    [DllImport("kernel32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
    private static extern bool EnumResourceTypes(IntPtr module, TypeVisitor visitor, IntPtr state);
    [DllImport("kernel32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
    private static extern bool EnumResourceNames(IntPtr module, IntPtr type, NameVisitor visitor, IntPtr state);
    [DllImport("kernel32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
    private static extern bool EnumResourceLanguages(IntPtr module, IntPtr type, IntPtr name, LanguageVisitor visitor, IntPtr state);

    private static void Require(bool expected, string message)
    {
        if (!expected) throw new InvalidDataException(message);
    }

    private static void Win32(bool succeeded, string operation)
    {
        if (!succeeded) throw new Win32Exception(Marshal.GetLastWin32Error(), operation);
    }

    private sealed class Icon
    {
        public readonly byte[] Group;
        public readonly byte[][] Images;

        public Icon(string path)
        {
            byte[] data = File.ReadAllBytes(path);
            Require(data.Length >= 6 && U16(data, 0) == 0 && U16(data, 2) == 1, "Invalid icon file.");
            int count = U16(data, 4);
            int directoryEnd = 6 + 16 * count;
            Require(count > 0 && directoryEnd <= data.Length, "Invalid icon image directory.");
            Group = new byte[6 + 14 * count];
            Images = new byte[count][];
            Buffer.BlockCopy(data, 0, Group, 0, 6);
            for (int i = 0; i < count; ++i)
            {
                int entry = 6 + 16 * i;
                int resource = 6 + 14 * i;
                int size = checked((int)U32(data, entry + 8));
                int position = checked((int)U32(data, entry + 12));
                Require(size > 0 && position >= directoryEnd && position <= data.Length - size, "Invalid icon image extent.");
                Images[i] = new byte[size];
                Buffer.BlockCopy(data, position, Images[i], 0, size);
                Buffer.BlockCopy(data, entry, Group, resource, 12);
                Group[resource + 12] = (byte)(i + 1);
                Group[resource + 13] = (byte)((i + 1) >> 8);
            }
        }
    }

    private static ushort U16(byte[] data, int at) { return BitConverter.ToUInt16(data, at); }
    private static uint U32(byte[] data, int at) { return BitConverter.ToUInt32(data, at); }
    private static void Put16(byte[] data, int at, ushort value) { Buffer.BlockCopy(BitConverter.GetBytes(value), 0, data, at, 2); }
    private static void Put32(byte[] data, int at, uint value) { Buffer.BlockCopy(BitConverter.GetBytes(value), 0, data, at, 4); }

    private static int Align(int value, int alignment)
    {
        Require(alignment > 0 && (alignment & (alignment - 1)) == 0, "Invalid PE alignment.");
        return checked((value + alignment - 1) & ~(alignment - 1));
    }

    private static byte[] ResourceTree(Icon icon, uint rva)
    {
        const uint Directory = 0x80000000;
        const int RootSize = 32;
        int imageCount = icon.Images.Length;
        int imageType = RootSize;
        int groupType = imageType + 16 + 8 * imageCount;
        int language = groupType + 24;
        int entry = language + 24 * (imageCount + 1);
        int payload = entry + 16 * (imageCount + 1);
        int size = payload + Align(icon.Group.Length, 4);
        foreach (byte[] bytes in icon.Images) size = checked(size + Align(bytes.Length, 4));
        byte[] data = new byte[size];

        // the pe tree has numeric type, name, and neutral-language levels.
        // directory links are relative to the tree; payload links are rvas.
        Put16(data, 14, 2);
        Put32(data, 16, IconImage);
        Put32(data, 20, Directory | (uint)imageType);
        Put32(data, 24, IconGroup);
        Put32(data, 28, Directory | (uint)groupType);
        Put16(data, imageType + 14, (ushort)imageCount);
        Put16(data, groupType + 14, 1);
        for (int i = 0; i <= imageCount; ++i)
        {
            bool group = i == imageCount;
            int name = group ? groupType + 16 : imageType + 16 + 8 * i;
            byte[] bytes = group ? icon.Group : icon.Images[i];
            Put32(data, name, group ? GroupId : (uint)(i + 1));
            Put32(data, name + 4, Directory | (uint)language);
            Put16(data, language + 14, 1);
            Put32(data, language + 20, (uint)entry);
            Put32(data, entry, checked(rva + (uint)payload));
            Put32(data, entry + 4, (uint)bytes.Length);
            Buffer.BlockCopy(bytes, 0, data, payload, bytes.Length);
            language += 24;
            entry += 16;
            payload += Align(bytes.Length, 4);
        }
        return data;
    }

    private sealed class Section
    {
        public readonly int Header, Offset, Length;
        public readonly uint Address, VirtualSize, Flags;

        public Section(byte[] data, int header)
        {
            Header = header;
            VirtualSize = U32(data, header + 8);
            Address = U32(data, header + 12);
            Length = checked((int)U32(data, header + 16));
            Offset = checked((int)U32(data, header + 20));
            Flags = U32(data, header + 36);
            Require(Offset <= data.Length - Length, "Invalid PE section extent.");
        }
    }

    private sealed class Image
    {
        public readonly byte[] Data;
        public readonly int Pe, Optional, HeaderSize, Resource;
        public readonly Dictionary<string, Section> Sections = new Dictionary<string, Section>(StringComparer.Ordinal);

        public Image(string path)
        {
            Data = File.ReadAllBytes(path);
            Require(Data.Length >= 64 && U16(Data, 0) == 0x5a4d, "Invalid DOS header.");
            Pe = checked((int)U32(Data, 60));
            Require(Pe <= Data.Length - 24 && U32(Data, Pe) == 0x00004550, "Invalid PE header.");
            Optional = Pe + 24;
            HeaderSize = U16(Data, Pe + 20);
            int count = U16(Data, Pe + 6);
            int table = Optional + HeaderSize;
            Require(table <= Data.Length && count > 0 && count <= (Data.Length - table) / 40, "Invalid PE section table.");
            Require(HeaderSize >= 152 && U16(Data, Optional) == 0x20b && U32(Data, Optional + 108) >= 5, "Expected a PE32+ optional header.");
            Resource = Optional + 128;
            Require(U32(Data, Optional + 144) == 0 && U32(Data, Optional + 148) == 0, "Signed PE images are not supported.");
            int end = 0;
            for (int i = 0; i < count; ++i)
            {
                int header = table + 40 * i;
                string name = Encoding.ASCII.GetString(Data, header, 8).TrimEnd('\0');
                Section section = new Section(Data, header);
                Sections.Add(name, section);
                end = Math.Max(end, section.Offset + section.Length);
            }
            Require(end == Data.Length, "The PE has trailing data outside its sections.");
        }

        public void RequireResourceFree()
        {
            Require(U32(Data, Resource) == 0 && U32(Data, Resource + 4) == 0 &&
                    !Sections.ContainsKey(".rsrc"), "Expected the original engine without a resource section.");
        }
    }

    public static void Embed(string original, string output, string iconPath)
    {
        Image source = new Image(original);
        source.RequireResourceFree();
        int optional = source.Optional;
        int section = optional + source.HeaderSize + 40 * source.Sections.Count;
        uint headers = U32(source.Data, optional + 60);
        Require(headers <= source.Data.Length && section + 40 <= headers, "No room for another PE section header.");
        for (int i = section; i < section + 40; ++i)
            Require(source.Data[i] == 0, "The new PE section header would overwrite existing bytes.");
        foreach (Section existing in source.Sections.Values)
            Require(existing.Length == 0 || existing.Offset >= headers, "A PE section overlaps its headers.");

        // append after the existing image. UpdateResource moves .reloc when
        // it adds an icon to this executable, so its original rva would change.
        int fileAlignment = checked((int)U32(source.Data, optional + 36));
        int sectionAlignment = checked((int)U32(source.Data, optional + 32));
        int offset = Align(source.Data.Length, fileAlignment);
        int address = Align(checked((int)U32(source.Data, optional + 56)), sectionAlignment);
        foreach (Section existing in source.Sections.Values)
            Require((ulong)existing.Address + Math.Max(existing.VirtualSize, (uint)existing.Length) <= (uint)address,
                    "The resource section would overlap an original section.");
        byte[] resources = ResourceTree(new Icon(iconPath), (uint)address);
        int rawSize = Align(resources.Length, fileAlignment);
        int imageSize = Align(checked(address + resources.Length), sectionAlignment);
        byte[] result = new byte[checked(offset + rawSize)];
        Buffer.BlockCopy(source.Data, 0, result, 0, source.Data.Length);
        Buffer.BlockCopy(resources, 0, result, offset, resources.Length);
        Put16(result, source.Pe + 6, checked((ushort)(source.Sections.Count + 1)));
        Put32(result, optional + 8, checked(U32(result, optional + 8) + (uint)rawSize));
        Put32(result, optional + 56, (uint)imageSize);
        Put32(result, optional + 64, 0);
        Put32(result, source.Resource, (uint)address);
        Put32(result, source.Resource + 4, (uint)resources.Length);
        Encoding.ASCII.GetBytes(".rsrc").CopyTo(result, section);
        Put32(result, section + 8, (uint)resources.Length);
        Put32(result, section + 12, (uint)address);
        Put32(result, section + 16, (uint)rawSize);
        Put32(result, section + 20, (uint)offset);
        Put32(result, section + 36, 0x40000040);
        using (var stream = new FileStream(output, FileMode.CreateNew, FileAccess.Write, FileShare.None))
            stream.Write(result, 0, result.Length);
    }

    private static void EqualBytes(byte[] a, int at, byte[] b, int bt, int count, string message)
    {
        for (int i = 0; i < count; ++i)
            if (a[at + i] != b[bt + i]) throw new InvalidDataException(message);
    }

    private static bool HeaderFieldChangedByResources(Image image, int at)
    {
        int relative = at - image.Optional;
        // section count, optional-header initialized data and image size,
        // checksum, and the resource data-directory entry.
        return (at >= image.Pe + 6 && at < image.Pe + 8)
            || (relative >= 8 && relative < 12)
            || (relative >= 56 && relative < 60)
            || (relative >= 64 && relative < 68)
            || (at >= image.Resource && at < image.Resource + 8);
    }

    private static void VerifyResources(string path, Icon icon)
    {
        IntPtr module = LoadLibraryEx(path, IntPtr.Zero, DataFileImageResource);
        Win32(module != IntPtr.Zero, "LoadLibraryEx resource-only");
        try
        {
            var types = new HashSet<long>();
            Win32(EnumResourceTypes(module, (m, type, state) => types.Add(type.ToInt64()), IntPtr.Zero), "EnumResourceTypes");
            Require(types.SetEquals(new long[] { IconImage, IconGroup }), "Unexpected PE resource type.");
            foreach (int kind in new int[] { IconGroup, IconImage })
            {
                IntPtr type = (IntPtr)kind;
                var names = new HashSet<long>();
                Win32(EnumResourceNames(module, type, (m, t, name, state) => names.Add(name.ToInt64()), IntPtr.Zero), "EnumResourceNames");
                int first = kind == IconGroup ? GroupId : 1;
                int count = kind == IconGroup ? 1 : icon.Images.Length;
                Require(names.Count == count, "Unexpected number of icon resources.");
                for (int i = 0; i < count; ++i)
                {
                    IntPtr name = (IntPtr)(first + i);
                    Require(names.Contains(first + i), "Missing icon resource.");
                    var languages = new HashSet<ushort>();
                    Win32(EnumResourceLanguages(module, type, name, (m, t, n, language, state) => languages.Add(language), IntPtr.Zero), "EnumResourceLanguages");
                    Require(languages.SetEquals(new ushort[] { 0 }), "Unexpected icon resource language.");
                    IntPtr found = FindResourceEx(module, type, name, 0);
                    Win32(found != IntPtr.Zero, "FindResourceEx");
                    byte[] expected = kind == IconGroup ? icon.Group : icon.Images[i];
                    Require(SizeofResource(module, found) == expected.Length, "Icon resource size differs.");
                    IntPtr resource = LoadResource(module, found);
                    Win32(resource != IntPtr.Zero, "LoadResource");
                    IntPtr data = LockResource(resource);
                    Require(data != IntPtr.Zero, "Could not read the icon resource.");
                    byte[] actual = new byte[expected.Length];
                    Marshal.Copy(data, actual, 0, actual.Length);
                    EqualBytes(expected, 0, actual, 0, actual.Length, "Icon resource bytes differ.");
                }
            }
        }
        finally
        {
            FreeLibrary(module);
        }
    }

    public static void Verify(string original, string output, string iconPath)
    {
        Image source = new Image(original);
        source.RequireResourceFree();
        Image result = new Image(output);
        Require(source.Pe == result.Pe && source.HeaderSize == result.HeaderSize, "PE header layout changed.");
        for (int i = 0; i < source.Optional + source.HeaderSize; ++i)
            Require(source.Data[i] == result.Data[i] || HeaderFieldChangedByResources(source, i),
                    "Unexpected PE header change at offset 0x" + i.ToString("X") + ".");

        Section resource;
        Require(result.Sections.Count == source.Sections.Count + 1 &&
                result.Sections.TryGetValue(".rsrc", out resource), "Expected one new resource section.");
        resource = result.Sections[".rsrc"];
        uint address = U32(result.Data, result.Resource);
        uint size = U32(result.Data, result.Resource + 4);
        Require(address >= resource.Address && size > 0 && (ulong)address + size <= (ulong)resource.Address + resource.VirtualSize &&
                (resource.Flags & 0x20000000) == 0, "Resource directory is outside the non-executable resource section.");
        foreach (KeyValuePair<string, Section> entry in source.Sections)
        {
            Section before = entry.Value;
            Section after;
            Require(result.Sections.TryGetValue(entry.Key, out after), "Missing original PE section: " + entry.Key);
            EqualBytes(source.Data, before.Header, result.Data, after.Header, 40, "Changed original PE section layout: " + entry.Key);
            EqualBytes(source.Data, before.Offset, result.Data, after.Offset, before.Length, "Changed original PE section bytes: " + entry.Key);
        }
        VerifyResources(output, new Icon(iconPath));
    }
}
'@
}

if (!$VerifyOnly) {
    if (Test-Path -LiteralPath $outputPath) { throw "Output already exists: $outputPath" }
    $parent = Split-Path -Parent $outputPath
    if (!(Test-Path -LiteralPath $parent -PathType Container)) { throw "Create the output folder first: $parent" }
    $temporary = Join-Path $parent ('.vi-engine-icon-' + [Guid]::NewGuid().ToString('N') + '.exe')
    try {
        [ViEngineIconResource]::Embed($sourcePath, $temporary, $iconPath)
        [ViEngineIconResource]::Verify($sourcePath, $temporary, $iconPath)
        [IO.File]::Move($temporary, $outputPath)
    } finally {
        if (Test-Path -LiteralPath $temporary -PathType Leaf) { Remove-Item -LiteralPath $temporary }
    }
} else {
    [ViEngineIconResource]::Verify($sourcePath, $outputPath, $iconPath)
}
Write-Output "Verified all original PE section bytes and the embedded icon: $outputPath"
