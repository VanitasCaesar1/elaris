"""Run in a job: checks every commit named on the command line alone. Prints one EACH line per commit."""
import os, re, subprocess, sys
KNOWN = ('customize_opens_beside_the_floating', 'heap_trim_tests::platform_guard', 'drop_hidden_images_and_park', 'catcher_maps',
         'live_runtime_async_system_fallbacks', 'rtl_mirrors_positive_and_negative_indent', 'el_icon_anim_fps_defaults_to_30hz',
         'oriented_frames_draw_like_frames_turned_upright', 'cjk_inline_code_chains_wrap_between_spans',
         'a_keyboard_surface_reuses_the_compiled_keymap', 'xkb_virtual_modifiers_distinguish_super_hyper')
SKIP = ['--skip', 'wayland_hidden_overlay_serves_peer_primary_selection']
bad = 0
def git(*a): return subprocess.run(['git', *a], capture_output=True, text=True, check=True).stdout
def run(cmd):
    print('+', cmd if isinstance(cmd, str) else ' '.join(cmd)[:300], flush=True)
    p = subprocess.run(cmd, shell=isinstance(cmd, str), stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, errors='replace')
    if p.returncode: print(p.stdout[-6000:], flush=True)
    return p.returncode, p.stdout
def tests(target, names):
    """Runs the tests called `names` (all of them if None) and says how it went."""
    global bad
    code, out = run(['cargo', 'test', '--locked', *target, '--no-fail-fast', '--', *(names or []), *SKIP])
    if 'could not compile' in out or not re.search(r'^test result', out, re.M) or 'signal: ' in out:
        bad += 1; return 'BROKEN'
    failed = {m for m in re.findall(r'^test (\S+) .*\.\.\. FAILED', out, re.M)}
    ours = [f for f in failed if not any(k in f for k in KNOWN)]
    passed = sum(int(n) for n in re.findall(r'^test result: .*? (\d+) passed', out, re.M))
    if ours: bad += 1
    return f'{passed} passed' + (f', known {len(failed) - len(ours)}' if len(failed) > len(ours) else '') + (f', FAILED {" ".join(ours)}' if ours else '')
def module(path):
    """The two outer modules of a source file of a crate: runtime/scroll/wheel.rs -> runtime::scroll."""
    parts = path.split('/src/', 1)[1].removesuffix('.rs').split('/')
    return '::'.join(parts[:2]) if len(parts) > 1 else None
for item in sys.argv[1:]:
    branch, sha = item.rsplit('=', 1)
    subprocess.run('git checkout -qf --detach ' + sha, shell=True, check=True)
    files = git('diff', '--name-only', '--diff-filter=d', sha + '~', sha).split()
    said = []
    code = [f for f in files if f.endswith(('.rs', '.toml', '.lock', '.patch', '.sh', '.py', '.yml'))]
    if any(f.endswith(('.rs', '.toml', '.lock')) for f in code):
        run('cargo update --workspace')
        lint, _ = run('./elaris check --only fmt && ./elaris check --only architecture && cargo clippy --workspace --all-targets --locked -- -D warnings')
        bad += lint != 0
        said.append(f'lint {lint}')
    else:
        lint, _ = run('./elaris check --only architecture')
        bad += lint != 0
        said.append(f'architecture {lint}')
    by_crate = {}
    for f in code:
        m = re.match(r'crates/([^/]+)/', f)
        if m and f.endswith('.rs'): by_crate.setdefault(m[1], []).append(f)
    for crate, changed in sorted(by_crate.items()):
        names = set()
        for f in changed:
            names.update(re.findall(r'#\[test\](?:\s*#\[[^\]]*\])*\s*fn (\w+)', open(f).read()))
        lib = [f for f in changed if '/src/' in f]
        if lib:
            filters = sorted(names | {m for m in map(module, lib) if m})
            whole = crate != 'elaris-ui' or not filters
            said.append(f'{crate} ' + tests(['-p', crate, '--lib'], None if whole else filters))
        if any('/tests/integration/' in f for f in changed) and names:
            said.append('integration ' + tests(['-p', crate, '--test', 'integration'], sorted(names)))
    if any(f.startswith('vendor/winit/') for f in code):
        # The window library is outside the workspace, so its own tests are built on their own.
        code_, out = run(['cargo', 'test', '--manifest-path', 'vendor/winit/Cargo.toml', '--lib', '--config', 'patch.crates-io.sctk-adwaita.path="vendor/sctk-adwaita"', '--', 'pointer::tests'])
        bad += code_ != 0; said.append('winit ' + ('; '.join(re.findall(r'^test result: (.*? passed)', out, re.M)) or 'BROKEN'))
    if any(f.startswith('src/') for f in code): said.append('browser ' + tests(['--bin', 'elaris'], None))
    if any(f.startswith('tools/') and f.endswith('.py') for f in code): said.append(f"tools {run('./elaris check --only tools-tests')[0]}")
    print(f"EACH {sha[:9]} {branch}: {'; '.join(said)} | {git('log', '-1', '--format=%s', sha).strip()}", flush=True)
sys.exit(1 if bad else 0)
