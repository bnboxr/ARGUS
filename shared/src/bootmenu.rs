//! Where `\ARGUS\BOOTMENU.CFG` lives — the one optional presentation file.
//!
//! The teal boot-manager screen that used to be drawn here was retired with
//! the boot-menu keyboard slice (2026-12-20). Its four rows ("ARGUS Linux",
//! "Advanced options for Linux", "Windows Boot Manager", "UEFI Firmware
//! Settings") and its two hint rows were string literals: none of them named
//! anything the loader could actually do, and the arrows and Enter the hints
//! advertised had no keyboard code behind them. The owner's decision is that
//! the menu shows only entries that work, so the screen is gone and `oxr` no
//! longer asks for it.
//!
//! What is left is the file path the loader still reads, so the two words the
//! file accepts keep their meaning: `log` asks for no menu at all (the plain
//! boot log console), anything else — including a missing file — leaves the
//! EMBER menu in [`crate::ember`] as the screen, with its entries built at
//! runtime by the loader.

/// The optional file on the ESP that can take the screen away from the menu.
///
/// It is a presentation preference and nothing more: nothing security-relevant
/// reads it, no entry comes from it, and every screen it can select is painted
/// only after the signed manifest has been verified.
pub const CFG_PATH: &str = "\\ARGUS\\BOOTMENU.CFG";
