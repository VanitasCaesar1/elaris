/// A shared engine starts with this, then little-endian 64-bit fields: whether it has cosmetic rules, the length of its
/// filters and the length of its selectors. The filters and the selectors follow.
const SNAPSHOT_MAGIC: [u8; 8] = *b"\xffELARIS2";
const HEADER_LENGTH: usize = 32;

/// The filters inside a mapped snapshot.
struct SharedFilters {
    snapshot: memmap2::Mmap,
    end: usize,
}

impl AsRef<[u8]> for SharedFilters {
    fn as_ref(&self) -> &[u8] {
        &self.snapshot[HEADER_LENGTH..self.end]
    }
}

impl GenericSelectorListRules {
    fn selectors(&self) -> std::collections::BTreeSet<&str> {
        self.always_needed
            .iter()
            .chain(self.by_class.values().flatten())
            .chain(self.by_id.values().flatten())
            .map(String::as_str)
            .collect()
    }
}

/// A file that holds `parts` and that nobody can change through the descriptor returned.
#[cfg(target_os = "linux")]
fn read_only_file(parts: &[&[u8]]) -> std::io::Result<std::fs::File> {
    use std::io::Write;
    use std::os::fd::{AsRawFd, FromRawFd};

    // SAFETY: The name is a C string, and a successful call returns a descriptor nothing else owns.
    let mut file = unsafe {
        let fd = libc::memfd_create(c"elaris-filters".as_ptr(), libc::MFD_CLOEXEC | libc::MFD_ALLOW_SEALING);
        if fd < 0 {
            return Err(std::io::Error::last_os_error());
        }
        std::fs::File::from_raw_fd(fd)
    };
    for part in parts {
        file.write_all(part)?;
    }
    let seals = libc::F_SEAL_WRITE | libc::F_SEAL_GROW | libc::F_SEAL_SHRINK | libc::F_SEAL_SEAL;
    // SAFETY: The descriptor is open, and F_ADD_SEALS takes an integer.
    if unsafe { libc::fcntl(file.as_raw_fd(), libc::F_ADD_SEALS, seals) } < 0 {
        return Err(std::io::Error::last_os_error());
    }
    Ok(file)
}

/// A file that holds `parts` and that nobody can change through the descriptor returned. Its name is gone, so it cannot
/// be opened again for writing.
#[cfg(not(target_os = "linux"))]
fn read_only_file(parts: &[&[u8]]) -> std::io::Result<std::fs::File> {
    use std::io::Write;

    let mut file = tempfile::NamedTempFile::with_prefix("elaris-filters-")?;
    for part in parts {
        file.write_all(part)?;
    }
    std::fs::File::open(file.path())
}

fn share(engine: &ContentBlockerEngine, has_cosmetic_rules: bool) -> std::io::Result<std::fs::File> {
    let filters = engine.engine.data();
    let mut selectors = String::new();
    for selector in engine.generic_selector_list_rules.selectors() {
        selectors.push_str(selector);
        selectors.push('\n');
    }
    read_only_file(&[
        &SNAPSHOT_MAGIC,
        &u64::from(has_cosmetic_rules).to_le_bytes(),
        &(filters.len() as u64).to_le_bytes(),
        &(selectors.len() as u64).to_le_bytes(),
        filters,
        selectors.as_bytes(),
    ])
}

fn open_shared(file: &std::fs::File) -> Option<(ContentBlockerEngine, bool)> {
    // SAFETY: The browser process made the file with `read_only_file`, so its contents and size never change. A private
    // mapping shares its pages like a shared one, and Linux before 6.7 refuses a shared mapping of a sealed file.
    let snapshot = unsafe { memmap2::MmapOptions::new().map_copy_read_only(file) }.ok()?;
    let (header, rest) = snapshot.split_at_checked(HEADER_LENGTH)?;
    let fields = header.strip_prefix(&SNAPSHOT_MAGIC)?.as_chunks().0;
    let [has_cosmetic_rules, filters_length, selectors_length] =
        <[[u8; 8]; 3]>::try_from(fields).ok()?.map(u64::from_le_bytes);
    let filters_length = usize::try_from(filters_length).ok()?;
    let (_, selectors) = rest.split_at_checked(filters_length)?;
    if selectors.len() as u64 != selectors_length {
        return None;
    }

    let mut generic_selector_list_rules = GenericSelectorListRules::default();
    for selector in std::str::from_utf8(selectors).ok()?.lines() {
        generic_selector_list_rules.add_selector(selector);
    }
    let filters = SharedFilters {
        snapshot,
        end: HEADER_LENGTH + filters_length,
    };
    // SAFETY: `share` wrote these bytes from `Engine::data` in this build, and the mapping cannot change.
    let mut engine = unsafe { adblock::engine::Engine::from_data(Box::new(filters)) };
    engine.use_resources(redirect_resources());
    Some((
        ContentBlockerEngine {
            engine,
            generic_selector_list_rules,
        },
        has_cosmetic_rules != 0,
    ))
}

/// A read-only file that holds the engine, for `elaris_content_blocker_open_shared`, or -1. The caller owns it.
#[unsafe(no_mangle)]
pub extern "C" fn elaris_content_blocker_share(engine: Option<&ContentBlockerEngine>, has_cosmetic_rules: bool) -> i32 {
    use std::os::fd::IntoRawFd;

    abort_on_panic(|| {
        engine
            .and_then(|engine| share(engine, has_cosmetic_rules).ok())
            .map_or(-1, IntoRawFd::into_raw_fd)
    })
}

/// The engine that a file from `elaris_content_blocker_share` holds, which reads its filters from the file's pages.
/// C++ frees it with `elaris_content_blocker_free`. Null where the file does not hold one. The caller keeps `fd`.
///
/// # Safety
/// `fd` must be a file that `elaris_content_blocker_share` returned in a process of this build.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn elaris_content_blocker_open_shared(
    fd: i32,
    has_cosmetic_rules: &mut bool,
) -> *mut ContentBlockerEngine {
    use std::os::fd::FromRawFd;

    abort_on_panic(|| {
        // SAFETY: The caller keeps the descriptor open, and ManuallyDrop leaves closing it to them.
        let file = std::mem::ManuallyDrop::new(unsafe { std::fs::File::from_raw_fd(fd) });
        let Some((engine, cosmetic)) = open_shared(&file) else {
            return std::ptr::null_mut();
        };
        *has_cosmetic_rules = cosmetic;
        Box::into_raw(Box::new(engine))
    })
}
