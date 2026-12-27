//! Executable / DLL names and the title-bar hook blacklist.
//! (The WacOS equivalent is `comum/nomes.h` + `comum/jogos.h`.)

pub const SHELL_EXE: &str = "LarpMacShell.exe";
pub const FINDER_EXE: &str = "LarpMacFinder.exe";
pub const SETTINGS_EXE: &str = "LarpMacSettings.exe";
pub const SETUP_EXE: &str = "LarpMacSetup.exe";
pub const TITLEBAR_DLL64: &str = "LarpMacWindow.dll";
pub const TITLEBAR_DLL32: &str = "LarpMacWindow32.dll";
pub const HOOK_LOADER64: &str = "LarpMacGancho.dll";
pub const HOOK_LOADER32: &str = "LarpMacGancho32.dll";
pub const CALC_EXE: &str = "LarpMacCalculator.exe";
pub const NOTES_EXE: &str = "LarpMacNotes.exe";
pub const TERMINAL_EXE: &str = "LarpMacTerminal.exe";
pub const ACTIVITY_EXE: &str = "LarpMacActivityMonitor.exe";
pub const CLOCK_EXE: &str = "LarpMacClock.exe";
pub const CALENDAR_EXE: &str = "LarpMacCalendar.exe";
pub const WEATHER_EXE: &str = "LarpMacWeather.exe";
pub const PHOTOS_EXE: &str = "LarpMacPhotos.exe";
pub const PREVIEW_EXE: &str = "LarpMacPreview.exe";
pub const TEXTEDIT_EXE: &str = "LarpMacTextEdit.exe";
pub const MUSIC_EXE: &str = "LarpMacMusic.exe";
pub const REMINDERS_EXE: &str = "LarpMacReminders.exe";
pub const CONTACTS_EXE: &str = "LarpMacContacts.exe";
pub const APPSTORE_EXE: &str = "LarpMacAppStore.exe";
pub const FORCEQUIT_EXE: &str = "LarpMacForceQuit.exe";
pub const SCREENSHOT_EXE: &str = "LarpMacScreenshot.exe";
pub const MAPS_EXE: &str = "LarpMacMaps.exe";
pub const SAFARI_EXE: &str = "LarpMacSafari.exe";

/// Install dir (per-user): %LOCALAPPDATA%\Programs\LarpMac
pub const INSTALL_SUBDIR: &str = "Programs\\LarpMac";
/// Settings / data dir name under %LOCALAPPDATA%.
pub const DATA_SUBDIR: &str = "LarpMac";
pub const SETTINGS_FILE: &str = "ajustes.txt";
/// Shared-memory map the tiny hook loader reads to find the current real DLL.
/// Shell owns it; every injected process maps it read-only.
pub const HOOK_MAP_NAME: &str = "Local\\LarpMacGanchoMapa1";
/// Broadcast string of WM_SETTINGCHANGE so injected windows re-apply glass.
pub const SETTING_CHANGE_TEXT: &str = "LarpMacSettings";

/// Processes the injected title-bar DLL must never load into: games and
/// launchers (anti-cheat), plus our own shell surfaces and the logon UI.
/// Mirrors the intent of WacOS's `jogos.h` game detection.
pub fn processo_bloqueado(exe_nome_lower: &str) -> bool {
    // our own processes paint their own bars
    if exe_nome_lower.starts_with("larpmac") {
        return true;
    }
    const BLOCK: &[&str] = &[
        // launchers / anti-cheat
        "steam.exe", "steamwebhelper.exe", "epicgameslauncher.exe", "riotclientservices.exe",
        "battle.net.exe", "agent.exe", "eadesktop.exe", "origin.exe", "gog galaxy.exe",
        "ubisoftconnect.exe", "ea app.exe", "easyscreenshot.exe",
        // anti-cheat user-mode pieces
        "easyanticheat.exe", "easyanticheat_eos.exe", "beservice.exe", "bedaisy.sys",
        "vgc.exe", "vgk.exe", "faceitservice.exe", "faceitclient.exe",
        // games (the always-growing usual suspects)
        "valorant.exe", "valorant-win64-shipping.exe", "fortniteclient-win64-shipping.exe",
        "cs2.exe", "dota2.exe", "leagueoflegends.exe", "apexlegends.exe", "r5apex.exe",
        "cod.exe", "warzone.exe", "minecraft.exe", "robloxplayerbeta.exe", "genshinimpact.exe",
        "gta5.exe", "redm.exe", "fivem.exe", "rustclient.exe", "deadlocked.exe",
        // full-screen / secure-adjacent
        "logonui.exe", "winlogon.exe", "csrss.exe", "dwm.exe",
    ];
    BLOCK.contains(&exe_nome_lower)
}

/// Window classes that never get a Mac title bar.
pub fn classe_bloqueada(classe: &str) -> bool {
    matches!(
        classe,
        "LarpMacBarra" | "LarpMacDock" | "LarpMacMesa" | "LarpMacPainel"
            | "LarpMacSpotlight" | "LarpMacLaunchpad" | "LarpMacMissao"
            | "LarpMacTroca" | "LarpMacFinder" | "Tooltips_class" | "SysShadow"
    )
}
