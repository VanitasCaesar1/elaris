p='src/app/tests/screen_costs.rs'; s=open(p).read()
s=s.replace('const SCREENS: [&str; 9] = [','const SCREENS: [&str; 13] = [\n    "tabs-scroll-icons",\n    "tabs-scroll-fraction",\n    "settings-scroll-fraction",\n    "tabs-hover-icons",')
s=s.replace('''        state.browser.activate_tab(active);
''','''        if name.contains("icons") || name.contains("fraction") {
            let ids: Vec<_> = state.browser.tabs().iter().map(|tab| tab.id()).collect();
            for id in ids {
                let icon = elaris_session::SessionFavicon::new(32, 32, vec![200; 32 * 32 * 4]);
                state.browser.tab_mut(id).unwrap().set_favicon(Some(std::sync::Arc::new(icon)));
            }
        }
        state.browser.activate_tab(active);
''',1)
s=s.replace('if down { -9.0 } else { 9.0 }','{ let d = if name.contains("fraction") { 3.640625 } else { 9.0 }; if down { -d } else { d } }')
open(p,'w').write(s)
s=open(p).read()
old='                hash.write(&target.read(device));'
assert old in s
s=s.replace(old,'''                let pixels = target.read(device);
                hash.write(&pixels);
                if let Ok(dir) = std::env::var("DUMP") {
                    std::fs::write(format!("{dir}/{name}-{frame:04}.raw"), &pixels).unwrap();
                }''')
open(p,'w').write(s)
