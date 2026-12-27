import sys

path = r'C:\AI-Workspace\VI-VODKA-Migration\VI\launcher\ViRuntime.cs'
with open(path, 'r', encoding='utf-8') as f:
    content = f.read()

# Change 1: Add Engine property to ViSettings
content = content.replace(
    'internal sealed class ViSettings\n{\n\n    public string GamePath',
    'internal sealed class ViSettings\n{\n\n    public string Engine { get; set; }\n\n    public string GamePath'
)

# Change 2: Add GetEngineExecutable and IsLarpEngine after EnginePath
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
    }'''

content = content.replace(old_ep, new_ep)

# Change 3: Modify StartInfo - replace bin=Path.GetDirectoryName(EnginePath) line
content = content.replace(
    'string bin=Path.GetDirectoryName(EnginePath);string game=Game(s);string cache=Cache(s);',
    'string engineExe=GetEngineExecutable(s);string bin=Path.GetDirectoryName(engineExe);string game=Game(s);string cache=Cache(s);bool larp=IsLarpEngine(s);'
)

# Change 4: Replace ProcessStartInfo(EnginePath) with ProcessStartInfo(engineExe)
content = content.replace(
    'var info=new ProcessStartInfo(EnginePath){',
    'var info=new ProcessStartInfo(engineExe){'
)

# Change 5: Replace VI env var block with conditional LARP/VI block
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

        if(larp){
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

content = content.replace(old_env, new_env)

with open(path, 'w', encoding='utf-8') as f:
    f.write(content)

print('All changes applied successfully')

# Verify
with open(path, 'r', encoding='utf-8') as f:
    verify = f.read()

checks = [
    ('Engine property', 'public string Engine { get; set; }'),
    ('GetEngineExecutable', 'internal static string GetEngineExecutable'),
    ('IsLarpEngine', 'internal static bool IsLarpEngine'),
    ('engineExe usage', 'engineExe=GetEngineExecutable(s)'),
    ('LARP_GAME_DIR', 'LARP_GAME_DIR'),
    ('IsLarpEngine in StartInfo', 'bool larp=IsLarpEngine(s)'),
]

for name, pattern in checks:
    if pattern in verify:
        print(f'  OK: {name}')
    else:
        print(f'  MISSING: {name}')
