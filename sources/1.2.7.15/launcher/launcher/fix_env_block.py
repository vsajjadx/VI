#!/usr/bin/env python3
"""Fix the StartInfo env block using line-based approach."""

path = r'C:\AI-Workspace\VI-VODKA-Migration\VI\launcher\ViRuntime.cs'

with open(path, 'r', encoding='utf-8') as f:
    content = f.read()

lines = content.split('\n')

# Find the StartInfo method and its VI env block
# The block is:
# Line N:   foreach(string k in env.Keys.Cast...env.Remove(k);
# Line N+1: (empty)
# Line N+2:   env["VI_GAME_DIR"]=...
# Line N+3: (empty)
# ...
# Line N+20: env["VI_LIVE_FILE"]=PanelFile;
# Line N+21: (empty)
# Line N+22:   env["VI_F2_FG"]=...

start_idx = None
for i in range(len(lines)):
    if 'foreach(string k in env.Keys.Cast<string>().Where(ViCompatibility.IsEngineEnvironmentVariable).ToArray())env.Remove(k);' in lines[i]:
        # Check if this is in StartInfo (look back for StartInfo signature)
        for j in range(max(0, i-10), i):
            if 'internal static ProcessStartInfo StartInfo' in lines[j]:
                start_idx = i
                break
        if start_idx:
            break

if start_idx is None:
    print('ERROR: Could not find the foreach line in StartInfo')
    # Try to find it anywhere
    for i in range(len(lines)):
        if 'foreach(string k in env.Keys.Cast<string>().Where(ViCompatibility.IsEngineEnvironmentVariable)' in lines[i]:
            print(f'Found foreach at line {i+1}, but not in StartInfo context')
    exit(1)

print(f'Found foreach at line {start_idx+1} (index {start_idx})')

# Find the end of the VI env block (VI_LIVE_FILE line)
end_idx = None
for i in range(start_idx, min(start_idx + 30, len(lines))):
    if 'env["VI_LIVE_FILE"]=PanelFile;' in lines[i]:
        end_idx = i
        break

if end_idx is None:
    print('ERROR: Could not find VI_LIVE_FILE line')
    exit(1)

print(f'VI env block: lines {start_idx+1} to {end_idx+1}')

# Build the replacement block
new_block = [
    '        if(IsLarpEngine(s)){',
    '            env["LARP_GAME_DIR"]=Path.GetDirectoryName(game);',
    '            env["LARP_CACHE_DIR"]=cache;',
    '            env["LARP_DATA_DIR"]=Data;',
    '            env["LARP_SHADER_REPLACE"]=Path.Combine(bin,"shader-replace");',
    '            env["LARP_DLSS_PATH"]=Path.Combine(bin,"dlss");',
    '            env["LARP_FSR_PATH"]=Path.Combine(bin,"fsr");',
    '            env["LARP_SDL_PATH"]=bin;',
    '            env["LARP_CONTROLS_INI"]=Controls;',
    '            env["LARP_GAME_TITLE_ID"]="7952987A";',
    '        } else {',
    '            env["VI_GAME_DIR"]=Path.GetDirectoryName(game);',
    '            env["VI_CACHE_DIR"]=cache;',
    '            env["VI_PIPELINE_CACHE_DIR"]=Path.Combine(cache,"pipelines");',
    '            env["VI_DATA_DIR"]=Data;',
    '            env["VI_SHADER_REPLACE"]=Path.Combine(bin,"shader-replace");',
    '            env["VI_DLSS_PATH"]=Path.Combine(bin,"dlss");',
    '            env["VI_FSR_PATH"]=Path.Combine(bin,"fsr");',
    '            env["VI_SDL_PATH"]=bin;',
    '            env["VI_CONTROLS_INI"]=Controls;',
    '            env["VI_LIVE_FILE"]=PanelFile;',
    '        }',
]

# Replace the block
new_lines = lines[:start_idx] + new_block + lines[end_idx+1:]

with open(path, 'w', encoding='utf-8') as f:
    f.write('\n'.join(new_lines))

print(f'Replaced {end_idx - start_idx + 1} lines with {len(new_block)} lines')

# Verify
with open(path, 'r', encoding='utf-8') as f:
    verify = f.read()

checks = [
    'LARP_GAME_TITLE_ID',
    'if(IsLarpEngine(s))',
    'LARP_GAME_DIR',
    'LARP_CACHE_DIR',
    'LARP_DATA_DIR',
]

print('\n=== Verification ===')
for check in checks:
    if check in verify:
        print(f'  OK: {check}')
    else:
        print(f'  MISSING: {check}')
