path = r'C:\AI-Workspace\VI-VODKA-Migration\VI\launcher\ViRuntime.cs'

# Read as binary to preserve exact line endings
with open(path, 'rb') as f:
    raw = f.read()

# Check actual line endings
has_crlf = b'\r\n' in raw
has_lf = b'\n' in raw
print(f'Has CRLF: {has_crlf}, Has LF: {has_lf}')

# Work with the text - Python text mode normalizes to \n
with open(path, 'r', encoding='utf-8') as f:
    content = f.read()

# The actual pattern (no blank lines between { and GamePath)
old = 'internal sealed class ViSettings\n{\n    public string GamePath'
new = 'internal sealed class ViSettings\n{\n    public string Engine { get; set; }\n\n    public string GamePath'

if old in content:
    content = content.replace(old, new)
    print('Engine property inserted (pattern 1)')
else:
    print('Pattern 1 not found')
    # Try with blank line
    old2 = 'internal sealed class ViSettings\n{\n\n    public string GamePath'
    if old2 in content:
        content = content.replace(old2, 'internal sealed class ViSettings\n{\n\n    public string Engine { get; set; }\n\n    public string GamePath')
        print('Engine property inserted (pattern 2)')
    else:
        print('ERROR: Could not find ViSettings pattern')
        idx = content.find('internal sealed class ViSettings')
        if idx >= 0:
            chunk = content[idx:idx+100]
            print(f'Found at {idx}: {repr(chunk)}')

with open(path, 'w', encoding='utf-8') as f:
    f.write(content)

# Verify
with open(path, 'r', encoding='utf-8') as f:
    verify = f.read()

if 'public string Engine { get; set; }' in verify:
    print('VERIFIED: Engine property exists')
else:
    print('ERROR: Engine property not found')
