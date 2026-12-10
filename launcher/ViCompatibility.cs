using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Runtime.InteropServices;

// Historical names are accepted only at this boundary when reading an existing installation.
// New settings, process environments and package filenames use the Vi names.
internal static class ViCompatibility {
    private static readonly string[] OldPrefixes = {
        "LARP_VI_", "LARP_", "DARNER_", "VICTORY_", "GIMZZY_", "CNF_"
    };

    internal static readonly string[] EngineProcessNames = {
        "VI-Engine", "VI-Runner", "vi", "larp", "VIsionEngine"
    };

    private static string CanonicalOptionKey(string key) {
        if (key == "LARP_SKODAR_PATH") return "VI_FG_PATH";
        foreach (string prefix in OldPrefixes) {
            if (key.StartsWith(prefix, StringComparison.Ordinal))
                return "VI_" + key.Substring(prefix.Length);
        }
        return key;
    }

    internal static Dictionary<string, string> NormalizeOptions(IDictionary<string, string> options) {
        var result = new Dictionary<string, string>(StringComparer.Ordinal);
        if (options == null) return result;
        foreach (var pair in options) {
            if (CanonicalOptionKey(pair.Key) == pair.Key) result[pair.Key] = pair.Value;
        }
        foreach (string prefix in OldPrefixes) {
            foreach (var pair in options) {
                if (!pair.Key.StartsWith(prefix, StringComparison.Ordinal)) continue;
                string canonical = CanonicalOptionKey(pair.Key);
                if (!result.ContainsKey(canonical)) result[canonical] = pair.Value;
            }
        }
        return result;
    }

    internal static bool IsEngineEnvironmentVariable(string name) {
        return name.StartsWith("VI_", StringComparison.OrdinalIgnoreCase)
            || OldPrefixes.Any(prefix => name.StartsWith(prefix, StringComparison.OrdinalIgnoreCase));
    }

    private const int D3DFeatureLevel12_0 = 0xc000;
    private const int D3D12Options5 = 27;
    private const int DxrTier11 = 11;
    private const int CheckFeatureSupportSlot = 13;
    private const ulong InlineRayQueryFlag = 0x100000;

    [StructLayout(LayoutKind.Sequential)]
    private struct Options5
    {
        public int SrvOnlyTiledResourceTier3;
        public int RenderPassTier;
        public int RaytracingTier;
    }

    [DllImport("d3d12.dll", ExactSpelling = true)]
    [DefaultDllImportSearchPaths(DllImportSearchPath.System32)]
    private static extern int D3D12GetInterface(ref Guid clsid, ref Guid iid, out IntPtr instance);

    [UnmanagedFunctionPointer(CallingConvention.StdCall)]
    private delegate int CreateDeviceFactory(IntPtr config, uint sdkVersion, [MarshalAs(UnmanagedType.LPStr)] string sdkPath, ref Guid iid, out IntPtr factory);

    [UnmanagedFunctionPointer(CallingConvention.StdCall)]
    private delegate int CreateDevice(IntPtr factory, IntPtr adapter, int featureLevel, ref Guid iid, out IntPtr device);

    [UnmanagedFunctionPointer(CallingConvention.StdCall)]
    private delegate int CheckFeatureSupport(IntPtr device, int feature, out Options5 options, uint size);

    private static IntPtr ComMethod(IntPtr instance, int slot)
    {
        return Marshal.ReadIntPtr(Marshal.ReadIntPtr(instance), slot * IntPtr.Size);
    }

    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
    private struct DxgiAdapterDescription
    {
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 128)]
        public string Description;
        public uint VendorId, DeviceId, SubSysId, Revision;
        public UIntPtr DedicatedVideoMemory, DedicatedSystemMemory, SharedSystemMemory;
        public uint LuidLowPart;
        public int LuidHighPart;
        public uint Flags;
    }

    [DllImport("dxgi.dll", ExactSpelling = true)]
    [DefaultDllImportSearchPaths(DllImportSearchPath.System32)]
    private static extern int CreateDXGIFactory1(ref Guid iid, out IntPtr factory);

    [UnmanagedFunctionPointer(CallingConvention.StdCall)]
    private delegate int EnumAdapters1(IntPtr factory, uint index, out IntPtr adapter);

    [UnmanagedFunctionPointer(CallingConvention.StdCall)]
    private delegate int GetDesc1(IntPtr adapter, out DxgiAdapterDescription description);

    internal static string DescribeGraphicsAdapter(string name, ulong dedicatedMiB)
    {
        string capacity = dedicatedMiB >= 1024
            ? (dedicatedMiB / 1024.0).ToString("0.##", CultureInfo.InvariantCulture) + " GiB"
            : dedicatedMiB.ToString(CultureInfo.InvariantCulture) + " MiB";
        return name + "  |  " + capacity + " VRAM";
    }

    internal static string[] ReadGraphicsAdapters()
    {
        const int enumAdapters1Slot = 12;
        const int getDesc1Slot = 10;
        const uint softwareAdapter = 2;
        var descriptions = new List<string>();
        var factoryId = new Guid("770aae78-f26f-4dba-a829-253c83d1b387"); // IDXGIFactory1
        IntPtr factory = IntPtr.Zero;
        try
        {
            if (CreateDXGIFactory1(ref factoryId, out factory) < 0 || factory == IntPtr.Zero)
                return descriptions.ToArray();

            var enumerate = (EnumAdapters1)Marshal.GetDelegateForFunctionPointer(
                ComMethod(factory, enumAdapters1Slot), typeof(EnumAdapters1));
            for (uint index = 0; ; index++)
            {
                IntPtr adapter = IntPtr.Zero;
                try
                {
                    if (enumerate(factory, index, out adapter) < 0 || adapter == IntPtr.Zero)
                        break;

                    var read = (GetDesc1)Marshal.GetDelegateForFunctionPointer(
                        ComMethod(adapter, getDesc1Slot), typeof(GetDesc1));
                    DxgiAdapterDescription description;
                    if (read(adapter, out description) >= 0 && (description.Flags & softwareAdapter) == 0
                        && !String.IsNullOrWhiteSpace(description.Description))
                    {
                        descriptions.Add(DescribeGraphicsAdapter(description.Description.Trim(),
                            description.DedicatedVideoMemory.ToUInt64() >> 20));
                    }
                }
                finally
                {
                    if (adapter != IntPtr.Zero) Marshal.Release(adapter);
                }
            }
        }
        catch (DllNotFoundException) { }
        catch (EntryPointNotFoundException) { }
        finally
        {
            if (factory != IntPtr.Zero) Marshal.Release(factory);
        }
        return descriptions.ToArray();
    }

    internal static int? ReadDefaultDxrTier(string bin)
    {
        // Use the same Agility SDK as the native engine, not the Windows inbox core.
        const uint runtimeSdk = 620;
        string sdkPath = Path.Combine(bin, "D3D12") + Path.DirectorySeparatorChar;
        string core = Path.Combine(sdkPath, "D3D12Core.dll");
        if (!File.Exists(core) || FileVersionInfo.GetVersionInfo(core).FileMinorPart != runtimeSdk) return null;

        var configClass = new Guid("7cda6aca-a03e-49c8-9458-0334d20e07ce"); // CLSID_D3D12SDKConfiguration
        var configId = new Guid("8aaf9303-ad25-48b9-9a57-d9c37e009d9f"); // ID3D12SDKConfiguration1
        var factoryId = new Guid("61f307d3-d34e-4e7c-8374-3ba4de23cccb"); // ID3D12DeviceFactory
        var deviceId = new Guid("189819f1-1db6-4b57-be54-1821339b85f7"); // ID3D12Device
        IntPtr config = IntPtr.Zero, factory = IntPtr.Zero, device = IntPtr.Zero;
        try
        {
            if (D3D12GetInterface(ref configClass, ref configId, out config) < 0 || config == IntPtr.Zero)
                return null;
            // SDK configuration 1's CreateDeviceFactory, then the factory's CreateDevice.
            var makeFactory = (CreateDeviceFactory)Marshal.GetDelegateForFunctionPointer(ComMethod(config, 4), typeof(CreateDeviceFactory));
            if (makeFactory(config, runtimeSdk, sdkPath, ref factoryId, out factory) < 0 || factory == IntPtr.Zero)
                return null;
            var makeDevice = (CreateDevice)Marshal.GetDelegateForFunctionPointer(ComMethod(factory, 9), typeof(CreateDevice));
            if (makeDevice(factory, IntPtr.Zero, D3DFeatureLevel12_0, ref deviceId, out device) < 0 || device == IntPtr.Zero)
                return null;
            var check = (CheckFeatureSupport)Marshal.GetDelegateForFunctionPointer(ComMethod(device, CheckFeatureSupportSlot), typeof(CheckFeatureSupport));
            Options5 options;
            return check(device, D3D12Options5, out options, (uint)Marshal.SizeOf(typeof(Options5))) >= 0
                ? (int?)options.RaytracingTier : null;
        }
        catch (DllNotFoundException) { return null; }
        catch (EntryPointNotFoundException) { return null; }
        finally
        {
            if (device != IntPtr.Zero) Marshal.Release(device);
            if (factory != IntPtr.Zero) Marshal.Release(factory);
            if (config != IntPtr.Zero) Marshal.Release(config);
        }
    }

    internal static string DxrStartupError(int? tier, string shaderFolder)
    {
        if (!tier.HasValue || tier.Value >= DxrTier11 || !Directory.Exists(shaderFolder))
            return null;
        if (!Directory.EnumerateFiles(shaderFolder, "*.dxil").Any(UsesInlineRayQueries))
            return null;

        string capability = tier.Value == 0 ? "no DXR support" : "DXR " + tier.Value / 10 + "." + tier.Value % 10;
        return "The selected GPU reports " + capability + ". The current Vi runtime requires DXR 1.1 for its startup ray-query shaders.";
    }

    private static bool UsesInlineRayQueries(string path)
    {
        using (var file = File.OpenRead(path))
        using (var dxil = new BinaryReader(file))
        {
            if (file.Length < 32 || dxil.ReadUInt32() != 0x43425844) return false; // DXBC
            file.Position = 28;
            uint count = dxil.ReadUInt32();
            if (count > (file.Length - 32) / sizeof(uint)) return false;
            for (int i = 0; i < count; i++)
            {
                file.Position = 32 + sizeof(uint) * (long)i;
                uint offset = dxil.ReadUInt32();
                if (offset > file.Length - 16) continue;
                file.Position = offset;
                if (dxil.ReadUInt32() != 0x30494653) continue; // SFI0
                uint size = dxil.ReadUInt32();
                return size >= sizeof(ulong) && size <= file.Length - file.Position
                    && (dxil.ReadUInt64() & InlineRayQueryFlag) != 0;
            }
        }
        return false;
    }

    internal static bool HasNativeMetadata(string root) {
        return File.Exists(Path.Combine(root, "VI-Native.json"))
            || File.Exists(Path.Combine(root, "VI-Gimzzy.json"));
    }

    internal static bool HasOfficialMetadata(string root) {
        return File.Exists(Path.Combine(root, "VI-Official.json"))
            || File.Exists(Path.Combine(root, "VI-Larp-Official.json"));
    }

    internal static bool HasAttribution(ISet<string> files) {
        return files.Contains("COPYING-NOTICES.txt") || files.Contains("COPYRIGHT-GIMZZY.txt");
    }

    internal static string NativeCacheDirectory(string configured, bool prepared) {
        string selected = Path.GetFullPath(configured);
        string root = Path.GetPathRoot(selected);
        selected = selected.TrimEnd(Path.DirectorySeparatorChar, Path.AltDirectorySeparatorChar);
        string parent = Path.GetDirectoryName(selected);
        if (String.IsNullOrEmpty(parent)) parent = root;
        string canonical = Path.Combine(parent, prepared ? "cache-native" : "cache-official");
        if (Directory.Exists(canonical)) return canonical;
        string previous = Path.Combine(parent, prepared ? "cache-gimzzy-v4" : "cache-larpcity-1.2.6-rc.2");
        return ViCacheReuse.HasCatalog(previous) ? previous : canonical;
    }

    internal static string BindingsForRead(string data, string fallback = null) {
        string canonical = Path.Combine(data, "vi-bindings.ini");
        if (File.Exists(canonical)) return canonical;
        string previous = Path.Combine(data, "gimzzy-bindings.ini");
        if (File.Exists(previous)) return previous;
        return fallback ?? canonical;
    }

    private static readonly string[] OldEnvironmentNames = {
        "DARNER_HDR","DARNER_HDR_MAX_NITS","DARNER_HDR_PAPER_WHITE","LARP_AFTERMATH",
        "LARP_AFTERMATH_PATH","LARP_ALIAS_POOL_DUMP","LARP_ALIAS_SHARE","LARP_AMD_GLASS_PREPASS",
        "LARP_ASK_WHY","LARP_ASYNC_COMPUTE","LARP_AUDIO_BUFFER_MS","LARP_AUDIO_DEVICE_MS",
        "LARP_AUDIO_LOCK","LARP_AUDIO_LOCK_MB","LARP_AUDIO_PRIORITY","LARP_AUDIO_REPORT",
        "LARP_BCPACK_FIX","LARP_BCPACK_SCALAR","LARP_BENCH_CSV","LARP_BORDERLESS_COMPOSED",
        "LARP_BORDERLESS_EXACT","LARP_BUCKET_CANARY","LARP_BUFFER_AHEAD","LARP_BUFFER_AHEAD_FRAME_MB",
        "LARP_BUFFER_AHEAD_FRAME_N","LARP_BUFFER_AHEAD_IDLE_MB","LARP_BUFFER_AHEAD_LEAD_MS","LARP_BULK_CORES",
        "LARP_BURY_LAG","LARP_BUS_ACCOUNT","LARP_BVH_FENCES","LARP_BYPASS_GAME_TAA",
        "LARP_CACHE_DIR","LARP_CAPTURE","LARP_CAPTURE_FRAMES","LARP_CAPTURE_WORLD",
        "LARP_CAPTURE_WORLD_EVERY","LARP_CAP_GUARD","LARP_CARD_FRAME_MS","LARP_CARD_RESERVE_MB",
        "LARP_CARD_TIMES","LARP_CARD_TIMES_CSV","LARP_CARD_WAIT","LARP_CARD_WAIT_BOUND_S",
        "LARP_COMPILE_ASYNC","LARP_COMPUTE_LIST_GATE","LARP_COMPUTE_QUEUE","LARP_COMPUTE_WAITS",
        "LARP_CONTROLS","LARP_CONTROLS_INI","LARP_COPY_MEMO","LARP_COPY_SLABS",
        "LARP_COPY_SLABS_CARD_MB","LARP_COPY_SLABS_MB","LARP_COPY_SLABS_MEM","LARP_CORES",
        "LARP_CRASH_DIR","LARP_CRASH_DUMP","LARP_CULL_FIRST","LARP_D3D12_DEBUG",
        "LARP_D3D12_DRED","LARP_D3D12_GBV","LARP_DATA_DIR","LARP_DEFAULTS",
        "LARP_DENORMALS","LARP_DISPLAY_MODE","LARP_DISPLAY_REPORT","LARP_DLSSG_UNLOCK",
        "LARP_DLSS_JITTER","LARP_DLSS_LOG","LARP_DLSS_PATH","LARP_DLSS_PRESET",
        "LARP_DLSS_RR","LARP_DLSS_RR_PRESET","LARP_DRIVER_CACHE_TRIM","LARP_DRIVE_BENCH",
        "LARP_DRIVE_BOOT","LARP_DRIVE_DIR","LARP_DRIVE_GOD","LARP_DRIVE_LAPS",
        "LARP_DRIVE_SETTLE","LARP_DRIVE_SPEED","LARP_DRIVE_STEP","LARP_DRIVE_TAPS",
        "LARP_DRIVE_UP","LARP_DSTORAGE_CACHE_CHECK","LARP_DSTORAGE_CACHE_GB","LARP_DSTORAGE_PREFETCH_MB",
        "LARP_DSTORAGE_PREFETCH_MIN_FREE_MB","LARP_DSTORAGE_PREFETCH_RECORD","LARP_DS_HAPTICS","LARP_DS_LIGHTBAR",
        "LARP_DS_TOUCHPAD","LARP_DS_TRIGGERS","LARP_DS_TRIGGER_RUMBLE","LARP_DS_TRIGGER_STRENGTH",
        "LARP_DUALSENSE","LARP_DUMP_DRAW_BYTES","LARP_DUMP_TARGETS","LARP_DXIL",
        "LARP_DYNAMIC_DEPTH_BIAS","LARP_EMIT_DUMP","LARP_EVEN_PACING","LARP_EXIT_AFTER",
        "LARP_EXIT_AFTER_S","LARP_EXIT_WHEN","LARP_EXIT_WHEN_FILE","LARP_EXPOSURE",
        "LARP_F16_NATIVE","LARP_FAST_HEAP_TABLES","LARP_FEED_MERGE","LARP_FEED_ON_STALL",
        "LARP_FG_BACKEND","LARP_FG_PACE_MADE","LARP_FILES_BUFFERED","LARP_FILLED_LEVELS",
        "LARP_FIRST_DRAW","LARP_FIRST_PERSON","LARP_FRAME_AHEAD","LARP_FRAME_CSV",
        "LARP_FRAME_GENERATION","LARP_FRAME_GENERATOR","LARP_FRAME_RATE","LARP_FRAME_TIMES",
        "LARP_FSR_PATH","LARP_FULLSCREEN","LARP_GAME_DIR","LARP_GPU_TIMING",
        "LARP_GRAPHICS","LARP_GRAPH_NODES","LARP_GRAPH_NODES_EACH","LARP_GRAPH_NODES_MS",
        "LARP_HAPTICS_GAIN_DB","LARP_HAPTICS_LOG","LARP_HDR","LARP_HDR_MAX_NITS",
        "LARP_HDR_PAPER_WHITE","LARP_HEAPL_KEEP","LARP_HEAPL_KEEP_MB","LARP_HEAPL_KEEP_REGIONS",
        "LARP_HEAP_AHEAD","LARP_HEAP_AHEAD_UPLOAD_HEAPS","LARP_HEAP_AHEAD_UPLOAD_MB","LARP_HEAP_BOUND",
        "LARP_HEAP_CHECK","LARP_HEAP_FEED_CUT","LARP_HEAP_TRACK","LARP_HOOK_CATCH",
        "LARP_HOST_MAX_WAVE","LARP_HOST_RAM_FLOOR_MB","LARP_HOST_STALL","LARP_INDIRECT_GUARD",
        "LARP_INPUT_SCRIPT","LARP_INTERP_HIGH_HALF","LARP_INTRO","LARP_JOIN_EDGES",
        "LARP_JOIN_WAKE","LARP_JOIN_WAKE_MS","LARP_KEEP_DRAWN","LARP_KEEP_DRAWN_PIPELINES",
        "LARP_KEEP_MB","LARP_KEEP_SIBLINGS","LARP_KEEP_WORLD_LOAD","LARP_KEPT_CAP_MB",
        "LARP_KEPT_CHECK","LARP_KEPT_MIPS_MB","LARP_KEPT_ORDER","LARP_KEYBOARD",
        "LARP_KEY_ICONS","LARP_LEAVE_OUT","LARP_LOG","LARP_LOOP_EXIT",
        "LARP_LOOP_REPORT","LARP_LUMASHARPEN","LARP_LUMASHARPEN_CLAMP","LARP_MAD64_CARRY_DWORDS",
        "LARP_MAP_MOUSE","LARP_MEM","LARP_MEMORY_ORPHANS","LARP_MEMORY_SAVER",
        "LARP_MEM_LINES","LARP_MEM_SPILL","LARP_MESH_EDGE_FLAGS","LARP_MESH_EXACT",
        "LARP_MFG_UNLOCKER","LARP_MFG_UNLOCKER_DLL","LARP_MNK_BINDINGS","LARP_MOUSE_CAMERA",
        "LARP_MOUSE_CAPTURE","LARP_MOUSE_INVERT_Y","LARP_MOUSE_SENS","LARP_NAME_OBJECTS",
        "LARP_NOTE_BUFFERS","LARP_NO_ADVISOR","LARP_NO_AIM_VIGNETTE","LARP_NO_LENS_FLARE",
        "LARP_NO_TEARING","LARP_NO_VIGNETTE","LARP_NVPROFILE","LARP_ONE_MAKER",
        "LARP_ONE_QUEUE","LARP_OPT_LIST_REUSE","LARP_OPT_RELEASE_HELD","LARP_OPT_VIEW_MIRROR",
        "LARP_OWNED","LARP_OWNERLESS_VIEWS","LARP_PAD_EFFECTS_LOG","LARP_PAD_HIDES_CURSOR",
        "LARP_PANEL_COLOR","LARP_PANEL_CORNER","LARP_PANEL_OPACITY","LARP_PANEL_SCALE",
        "LARP_PANEL_SMALL_DETAIL","LARP_PATCH_CLZERO","LARP_PATCH_WAITS","LARP_PERF_OVERLAY",
        "LARP_PHOTO_DIR","LARP_PIPELINE_CACHE_DIR","LARP_PIPELINE_HOLD_PRIORITY","LARP_PIPELINE_STARTUP_WAIT",
        "LARP_PIPELINE_THREADS","LARP_PIPELINE_WAIT_MS","LARP_PIX","LARP_PLACED_PADDING",
        "LARP_PLACE_LINE","LARP_PLACE_MOVE","LARP_PLACE_MOVE_MB","LARP_PRELOAD",
        "LARP_PRELOAD_THREADS","LARP_PRESENT_QUEUE","LARP_PRESENT_QUEUE_PARTS","LARP_PRESENT_SIZE",
        "LARP_PRETEND_GPU","LARP_PRIORITY_BOOST","LARP_PROMPTS","LARP_QUAD_PREWARM",
        "LARP_RAM_ACCOUNT","LARP_RAM_KEEP_FREE_MB","LARP_RAM_TRIM","LARP_RANGE_LOCK",
        "LARP_RANGE_PATCH","LARP_RAY_TRACING","LARP_READBACK_LOCK","LARP_RECORD",
        "LARP_RECORD_BACKLOG_MB","LARP_RECORD_CHUNK_MB","LARP_RECORD_CONSTANTS","LARP_RECORD_COPIES",
        "LARP_RECORD_CROP","LARP_RECORD_DEPTH","LARP_RECORD_FIRST","LARP_RECORD_FLASH",
        "LARP_RECORD_POOL_MB","LARP_RECORD_RING_MB","LARP_RECORD_SIDE","LARP_RECORD_SIDE_BOOST",
        "LARP_RECORD_SIDE_CYCLE","LARP_RECORD_SIDE_PARTS","LARP_RECORD_SIDE_POOLS","LARP_RECORD_SIDE_RESERVE",
        "LARP_RECORD_TOGGLE_GB","LARP_RECSET_CHECK","LARP_RECSET_GUARD","LARP_REFLEX",
        "LARP_REFLEX_LATENCY","LARP_REFLEX_LIMIT","LARP_REFLEX_SLEEP","LARP_RELAUNCHED_FROM",
        "LARP_RENDER_LOCKS","LARP_RESOLUTION","LARP_ROWS_KEEP","LARP_RR_ROOT",
        "LARP_RT_BUILD_QUEUE","LARP_RT_FAST_TRACE","LARP_RT_POSITIONS_MB","LARP_RT_STRUCT_CACHE",
        "LARP_RT_STRUCT_CACHE_MB","LARP_RT_STRUCT_CACHE_SECS","LARP_RT_WHOLE","LARP_SAMPLER_ORDER",
        "LARP_SAVE_NEWEST","LARP_SDL_PATH","LARP_SEND_AS_PREPARED","LARP_SEND_AS_PREPARED_PARTS",
        "LARP_SETTLE_AT_PRESENT","LARP_SHADER_LOOP_LIMIT","LARP_SHADER_NAMES","LARP_SHADER_OPT",
        "LARP_SHADER_REPLACE","LARP_SHADER_SAVE","LARP_SHADER_SAVE_ONLY","LARP_SHAPE_CAP",
        "LARP_SHARPENING","LARP_SIMD","LARP_SIMD_AUDIO","LARP_SIMD_FMA",
        "LARP_SIMD_MEMORY","LARP_SIMD_VERIFY","LARP_SKIP_PIPELINES","LARP_SKODAR_PATH",
        "LARP_SLFG_CAMERA","LARP_SLFG_DILATED","LARP_SLFG_JITTERED","LARP_SLFG_MATRICES",
        "LARP_SPECKLE_FILTER","LARP_STACKS","LARP_STACKS_AT_KILL","LARP_STALL_S",
        "LARP_STALL_STACKS","LARP_STALL_STACKS_MS","LARP_STORAGE_WORKERS","LARP_STREAMED_FINAL_CHECK",
        "LARP_STREAMLINE_DIR","LARP_STREAMLINE_LOG","LARP_STREAMLINE_PATH","LARP_STRETCH",
        "LARP_SUBMIT_PHASES","LARP_SUBMIT_SPLIT","LARP_SUBRENDER_WORKERS","LARP_SWEEP",
        "LARP_TEXTURE_AT_CACHE","LARP_TEXTURE_DETAIL","LARP_TEX_BEFORE_LOCK","LARP_TEX_MAKE",
        "LARP_TEX_RECYCLE_MB","LARP_TEX_SPARES","LARP_TEX_SPARES_MB","LARP_TEX_SPARES_N",
        "LARP_TILE_ALLOC_PATCH","LARP_TITLE_STALL_HOLD","LARP_TITLE_WATCHDOG","LARP_TITLE_WRITES",
        "LARP_TRACY_FINE","LARP_TRACY_WAIT","LARP_UPSCALER","LARP_UPSCALER_SCALE",
        "LARP_URGENT_THREADS","LARP_VEHICLE_AUTO_CENTER","LARP_VIBRANCE","LARP_VIBRANCE_BALANCE",
        "LARP_VIEW_FINISH_GUARD","LARP_VIEW_HOLD","LARP_VIEW_LIMIT","LARP_VIEW_OUTSIDE_LOCK",
        "LARP_VIEW_OUTSIDE_LOCK_SEEN","LARP_VIEW_PADDING","LARP_VIEW_SHAPES","LARP_VIEW_SHAPES_FRAMES",
        "LARP_VIEW_STRIPES","LARP_VI_BINDINGS","LARP_VI_DISCOVERY_ONLY","LARP_VI_F2_FG",
        "LARP_VI_FG_HOTKEY","LARP_VI_FPS_HUD","LARP_VI_LIVE_FILE","LARP_VI_PREPARE_ONLY",
        "LARP_VI_PRESTART","LARP_VI_START_ACK","LARP_VI_WHEEL_MODE","LARP_WALK_KEY",
        "LARP_WALK_SCALE","LARP_WARM","LARP_WARM_LATER","LARP_WARM_LATER_IN_PLAY",
        "LARP_WARM_START_S","LARP_WARP","LARP_WATCH_PICKS","LARP_WATER_CLEAR",
        "LARP_WCHEAP_FINAL_CHECK","LARP_WC_KEEP","LARP_WC_KEEP_MB","LARP_WEATHER_FIX",
        "LARP_WHEEL_SCROLL_INVERT","LARP_WRITERS","LARP_XMA_HOLD_MS","LARP_XMA_LEAD_MS",
        "LARP_XMA_REFILL","VICTORY_BENCH_CSV","VICTORY_DLSS_PRESET","VICTORY_FULLSCREEN",
        "VICTORY_HEAPL_KEEP","VICTORY_MOUSE_CAPTURE",
    };

    internal static void PrepareLegacyEnvironment(System.Diagnostics.ProcessStartInfo start, string root) {
        if (File.Exists(Path.Combine(root, "VI-Native.json"))
            || File.Exists(Path.Combine(root, "VI-Official.json"))) return;
        if (!HasNativeMetadata(root) && !HasOfficialMetadata(root)) return;
        foreach (string previous in OldEnvironmentNames) {
            string value = start.EnvironmentVariables[CanonicalOptionKey(previous)];
            if (value != null) start.EnvironmentVariables[previous] = value;
        }
    }
}
