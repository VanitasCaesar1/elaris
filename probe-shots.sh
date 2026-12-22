# Runs on main: captures the browser's surfaces, then the same on the nested branch, and compares.
fewer() { python3 - <<'P'
p = "src/app/tests/settings_shots.rs"
s = open(p).read()
a, b = s.index("const SIZES:"), s.index("];", s.index("const SIZES:")) + 2
s = s[:a] + 'const SIZES: [(&str, (f32, f32)); 2] = [("wide", (1280.0, 860.0)), ("narrow", (640.0, 860.0))];' + s[b:]
assert s.count("for dark in [false, true] {") == 1
open(p, "w").write(s.replace("for dark in [false, true] {", "for dark in [true] {"))
P
}
shots() { # folder, scale
  mkdir -p "$1"; date
  ELARIS_SETTINGS_SHOTS=$1 ELARIS_SETTINGS_SCALE=$2 timeout 900 cargo test --locked --bin elaris -- settings_screenshots --ignored > "$1.txt" 2>&1
  echo "PROBE shots run $1: $(grep -aE '^test |^error|could not compile|panicked' "$1.txt" | cut -c1-200 | head -3 | tr '\n' '|') $(ls "$1" | wc -l) files"; date
}
pip install --quiet --break-system-packages pillow numpy 2>&1 | tail -1
fewer; shots /tmp/s/main125 1.25; shots /tmp/s/again125 1.25; shots /tmp/s/main2 2.0
git checkout -q 4ff5ff5b884ba682e0b3f44cd3d0201929578033 -- crates src
fewer; shots /tmp/s/nested125 1.25
python3 probe-shots.py /tmp/s/main125 /tmp/s/again125 /tmp/s/nested125 1.25
shots /tmp/s/nested2 2.0
python3 probe-shots.py /tmp/s/main2 /tmp/s/again125 /tmp/s/nested2 2.0
