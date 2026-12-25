//! The programs in the start menu, as the shell lists them, and starting one.

use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::UI::Shell::{
    BHID_EnumItems, FOLDERID_AppsFolder, IEnumShellItems, IShellItem, KF_FLAG_DEFAULT,
    SEE_MASK_FLAG_NO_UI, SEE_MASK_IDLIST, SHELLEXECUTEINFOW, SHGetKnownFolderItem,
    SHParseDisplayName, SIGDN, SIGDN_NORMALDISPLAY, SIGDN_PARENTRELATIVEPARSING, ShellExecuteExW,
};
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::core::{HSTRING, Result};

use super::icons::{Com, Pidl};
use crate::StartMenuEntry;

/// More than anybody has.
const MOST: usize = 5000;

fn text(item: &IShellItem, kind: SIGDN) -> Option<String> {
    // SAFETY: plain query on a live interface; the string belongs to us and is
    // freed once it is copied.
    unsafe {
        let name = item.GetDisplayName(kind).ok()?;
        let text = name.to_string().ok();
        CoTaskMemFree(Some(name.0.cast()));
        text
    }
}

pub(crate) fn all() -> Result<Vec<StartMenuEntry>> {
    let _com = Com::start();
    // SAFETY: COM runs on this thread; `FOLDERID_AppsFolder` is a static.
    let items: IEnumShellItems = unsafe {
        let folder: IShellItem = SHGetKnownFolderItem(&FOLDERID_AppsFolder, KF_FLAG_DEFAULT, None)?;
        folder.BindToHandler(None, &BHID_EnumItems)?
    };
    let mut found = Vec::new();
    while found.len() < MOST {
        let mut next = [None];
        // SAFETY: room for the one item asked for.
        if unsafe { items.Next(&mut next, None) }.is_err() {
            break;
        }
        let [Some(item)] = next else { break };
        if let (Some(name), Some(id)) = (
            text(&item, SIGDN_NORMALDISPLAY),
            text(&item, SIGDN_PARENTRELATIVEPARSING),
        ) {
            found.push(StartMenuEntry { name, id });
        }
    }
    Ok(found)
}

/// The entry with this id; an error if there is none any more.
fn find(id: &str) -> Result<Pidl> {
    let path = HSTRING::from(format!("shell:AppsFolder\\{id}"));
    let mut entry = Pidl(std::ptr::null_mut());
    // SAFETY: both pointers reference live locals; `Pidl` frees the result.
    unsafe { SHParseDisplayName(&path, None, &raw mut entry.0, 0, None) }?;
    Ok(entry)
}

/// As if it was clicked in the start menu: no arguments, no command line.
pub(crate) fn start(id: &str) -> Result<()> {
    let _com = Com::start();
    let entry = find(id)?;
    let mut order = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_IDLIST | SEE_MASK_FLAG_NO_UI,
        nShow: SW_SHOWNORMAL.0,
        lpIDList: entry.0.cast(),
        ..Default::default()
    };
    // SAFETY: the structure has its own size in it and `entry` outlives the call.
    unsafe { ShellExecuteExW(&raw mut order) }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Only looks; nothing is started.
    #[test]
    fn finds_what_it_lists() {
        let _com = Com::start();
        let all = all().unwrap_or_default();
        let lost = all.iter().filter(|entry| find(&entry.id).is_err()).count();
        assert!(lost * 10 <= all.len(), "{lost} of {}", all.len());
        assert!(find("no.such.program.anywhere").is_err());
    }
}
