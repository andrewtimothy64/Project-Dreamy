use windows::core::HSTRING;
use windows::Win32::Foundation::{HWND, POINT};
use windows::Win32::UI::WindowsAndMessaging::*;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum MenuCommand {
    Reload,
    Home,
}

/// Menu utama. Popup native adalah jendela top-level, jadi selalu di atas
/// WebView2 dan otomatis bisa digulir kalau itemnya melebihi tinggi layar.
pub struct AppMenu;

impl AppMenu {
    /// Item baru cukup ditambahkan di sini.
    const ITEMS: &'static [(MenuCommand, &'static str)] = &[
        (MenuCommand::Reload, "Muat ulang"),
        (MenuCommand::Home, "Beranda"),
    ];

    /// Tampilkan menu dengan sudut kanan-atas di `anchor` (koordinat layar).
    /// Memblokir sampai menu ditutup dan menjalankan message loop sendiri,
    /// jadi pemanggil tidak boleh sedang meminjam `Window`.
    pub fn show(owner: HWND, anchor: POINT) -> Option<MenuCommand> {
        unsafe {
            let menu = CreatePopupMenu().ok()?;
            for (index, (_, label)) in Self::ITEMS.iter().enumerate() {
                // id 0 berarti "batal" pada TPM_RETURNCMD.
                let _ = AppendMenuW(menu, MF_STRING, index + 1, &HSTRING::from(*label));
            }
            let id = TrackPopupMenu(
                menu,
                TPM_RIGHTALIGN | TPM_TOPALIGN | TPM_RETURNCMD | TPM_NONOTIFY,
                anchor.x,
                anchor.y,
                None,
                owner,
                None,
            );
            let _ = DestroyMenu(menu);
            Self::command(id.0 as usize)
        }
    }

    fn command(id: usize) -> Option<MenuCommand> {
        Self::ITEMS.get(id.checked_sub(1)?).map(|(command, _)| *command)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn menu_ids_map_back_to_their_command() {
        assert_eq!(AppMenu::command(0), None);
        assert_eq!(AppMenu::command(1), Some(MenuCommand::Reload));
        assert_eq!(AppMenu::command(2), Some(MenuCommand::Home));
        assert_eq!(AppMenu::command(AppMenu::ITEMS.len() + 1), None);
    }
}
