path = r'C:\AI-Workspace\VI-VODKA-Migration\VI\launcher\ViRuntime.cs'
with open(path, 'r', encoding='utf-8') as f:
    content = f.read()

# The file uses \r\n line endings
# Pattern: "internal sealed class ViSettings\r\n{\r\n    public string GamePath"
old = 'internal sealed class ViSettings\r\n{\r\n    public string GamePath'
new = 'internal sealed class ViSettings\r\n{\r\n    public string Engine { get; set; }\r\n\r\n    public string GamePath'

if old in content:
    content = content.replace(old, new)
    print('Engine property inserted')
else:
    print('Pattern not found, trying alternative...')
    # Try without blank lines
    old2 = 'internal sealed class ViSettings\r\n{\r\n\r\n    public string GamePath'
    if old2 in content:
        content = content.replace(old2, 'internal sealed class ViSettings\r\n{\r\n\r\n    public string Engine { get; set; }\r\n\r\n    public string GamePath')
        print('Engine property inserted (alt pattern)')
    else:
        print('ERROR: Could not find ViSettings pattern')
        # Debug
        idx = content.find('internal sealed class ViSettings')
        if idx >= 0:
            chunk = content[idx:idx+150]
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
