#!/usr/bin/env python3
"""Apply all engine selection fixes to ViRuntime.cs in one pass."""

path = r'C:\AI-Workspace\VI-VODKA-Migration\VI\launcher\ViRuntime.cs'

with open(path, 'r', encoding='utf-8') as f:
    lines = f.readlines()

# Remove trailing newlines for manipulation, we'll re-add them
content = ''.join(lines)

# === Change 1: Add Engine property to ViSettings ===
# Find "internal sealed class ViSettings\n{\n    public string GamePath"
# and insert Engine property before GamePath
old_vs = 'internal sealed class ViSettings\n{\n    public string GamePath'
new_vs = 'internal sealed class ViSettings\n{\n    public string Engine { get; set; }\n\n    public string GamePath'
if old_vs in content:
    content = content.replace(old_vs, new_vs, 1)
    print('Change 1: Engine property added to ViSettings')
else:
    print('ERROR: Change 1 - ViSettings pattern not found')

# === Change 2: Add GetEngineExecutable and IsLarpEngine after EnginePath ===
old_ep = '    public static string EnginePath {get{return Path.Combine(Root,"bin","VI-Engine.exe");}}'
new_ep = '''    public static string EnginePath {get{return Path.Combine(Root,"bin","VI-Engine.exe");}}

    internal static string GetEngineExecutable(ViSettings s)
    {
        string engine = String.IsNullOrEmpty(s.Engine) ? "vi" : s.Engine.ToLowerInvariant();
        switch (engine)
        {
            case "vodka":
                {
                    var p = Path.Combine(Root, "bin", "engines", "vodka", "vodka.exe");
                    if (File.Exists(p)) return p;
                    throw new IOException("VODKA engine not found at " + p);
                }
            case "tequila":
                {
                    var p = Path.Combine(Root, "bin", "engines", "tequila", "tequila.exe");
                    if (File.Exists(p)) return p;
                    throw new IOException("Tequila engine not found at " + p);
                }
            case "vi":
            default:
                return EnginePath;
        }
    }

    internal static bool IsLarpEngine(ViSettings s)
    {
        string engine = String.IsNullOrEmpty(s.Engine) ? "vi" : s.Engine.ToLowerInvariant();
        return engine == "vodka" || engine == "tequila";
    }
'''
if old_ep in content:
    content = content.replace(old_ep, new_ep, 1)
    print('Change 2: GetEngineExecutable and IsLarpEngine methods added')
else:
    print('ERROR: Change 2 - EnginePath pattern not found')

# === Change 3: Modify StartInfo - engineExe and larp variables ===
old_start = 'string bin=Path.GetDirectoryName(EnginePath);string game=Game(s);string cache=Cache(s);'
new_start = 'string engineExe=GetEngineExecutable(s);string bin=Path.GetDirectoryName(engineExe);string game=Game(s);string cache=Cache(s);bool larp=IsLarpEngine(s);'
if old_start in content:
    content = content.replace(old_start, new_start, 1)
    print('Change 3: StartInfo engineExe/larp variables added')
else:
    print('ERROR: Change 3 - StartInfo bin pattern not found')

# === Change 4: Replace ProcessStartInfo(EnginePath) with ProcessStartInfo(engineExe) ===
old_ps = 'var info=new ProcessStartInfo(EnginePath){'
new_ps = 'var info=new ProcessStartInfo(engineExe){'
if old_ps in content:
    content = content.replace(old_ps, new_ps, 1)
    print('Change 4: ProcessStartInfo uses engineExe')
else:
    print('ERROR: Change 4 - ProcessStartInfo pattern not found')

# === Change 5: Replace VI env block with conditional LARP/VI block ===
old_env = '''        foreach(string k in env.Keys.Cast<string>().Where(ViCompatibility.IsEngineEnvironmentVariable).ToArray())env.Remove(k);

        env["VI_GAME_DIR"]=Path.GetDirectoryName(game);

        env["VI_CACHE_DIR"]=cache;

        env["VI_PIPELINE_CACHE_DIR"]=Path.Combine(cache,"pipelines");

        env["VI_DATA_DIR"]=Data;

        env["VI_SHADER_REPLACE"]=Path.Combine(bin,"shader-replace");

        env["VI_DLSS_PATH"]=Path.Combine(bin,"dlss");

        env["VI_FSR_PATH"]=Path.Combine(bin,"fsr");

        env["VI_SDL_PATH"]=bin;

        env["VI_CONTROLS_INI"]=Controls;

        env["VI_LIVE_FILE"]=PanelFile;'''

new_env = '''        foreach(string k in env.Keys.Cast<string>().Where(ViCompatibility.IsEngineEnvironmentVariable).ToArray())env.Remove(k);

        if(IsLarpEngine(s)){
            env["LARP_GAME_DIR"]=Path.GetDirectoryName(game);
            env["LARP_CACHE_DIR"]=cache;
            env["LARP_DATA_DIR"]=Data;
            env["LARP_SHADER_REPLACE"]=Path.Combine(bin,"shader-replace");
            env["LARP_DLSS_PATH"]=Path.Combine(bin,"dlss");
            env["LARP_FSR_PATH"]=Path.Combine(bin,"fsr");
            env["LARP_SDL_PATH"]=bin;
            env["LARP_CONTROLS_INI"]=Controls;
            env["LARP_GAME_TITLE_ID"]="7952987A";
        } else {
            env["VI_GAME_DIR"]=Path.GetDirectoryName(game);
            env["VI_CACHE_DIR"]=cache;
            env["VI_PIPELINE_CACHE_DIR"]=Path.Combine(cache,"pipelines");
            env["VI_DATA_DIR"]=Data;
            env["VI_SHADER_REPLACE"]=Path.Combine(bin,"shader-replace");
            env["VI_DLSS_PATH"]=Path.Combine(bin,"dlss");
            env["VI_FSR_PATH"]=Path.Combine(bin,"fsr");
            env["VI_SDL_PATH"]=bin;
            env["VI_CONTROLS_INI"]=Controls;
            env["VI_LIVE_FILE"]=PanelFile;
        }'''

if old_env in content:
    content = content.replace(old_env, new_env, 1)
    print('Change 5: StartInfo env block replaced with conditional LARP/VI')
else:
    print('ERROR: Change 5 - VI env block pattern not found')
    # Debug: show what's around the foreach line in StartInfo
    idx = content.find('foreach(string k in env.Keys.Cast<string>().Where(ViCompatibility.IsEngineEnvironmentVariable)')
    if idx >= 0:
        print(f'Found foreach at char {idx}')
        chunk = content[idx:idx+800]
        print(f'Context: {repr(chunk[:400])}')

# Write the modified content
with open(path, 'w', encoding='utf-8') as f:
    f.write(content)

print(f'\nFile written. Total chars: {len(content)}')

# === Verification ===
with open(path, 'r', encoding='utf-8') as f:
    verify = f.read()

checks = [
    ('Engine property', 'public string Engine { get; set; }'),
    ('GetEngineExecutable', 'internal static string GetEngineExecutable'),
    ('IsLarpEngine', 'internal static bool IsLarpEngine'),
    ('engineExe=GetEngineExecutable', 'engineExe=GetEngineExecutable(s)'),
    ('bool larp=IsLarpEngine', 'bool larp=IsLarpEngine(s)'),
    ('LARP_GAME_DIR', 'LARP_GAME_DIR'),
    ('LARP_CACHE_DIR', 'LARP_CACHE_DIR'),
    ('LARP_DATA_DIR', 'LARP_DATA_DIR'),
    ('LARP_SHADER_REPLACE', 'LARP_SHADER_REPLACE'),
    ('LARP_GAME_TITLE_ID', 'LARP_GAME_TITLE_ID'),
    ('ProcessStartInfo(engineExe)', 'ProcessStartInfo(engineExe){'),
    ('IsLarpEngine(s) in if', 'if(IsLarpEngine(s))'),
]

print('\n=== Verification ===')
all_ok = True
for name, pattern in checks:
    if pattern in verify:
        print(f'  OK: {name}')
    else:
        print(f'  MISSING: {name}')
        all_ok = False

if all_ok:
    print('\nAll changes verified successfully!')
else:
    print('\nSome changes are missing - check errors above')
