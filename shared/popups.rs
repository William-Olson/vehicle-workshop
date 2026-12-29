//! Generate the controller locally. A package only selects its actuator.
pub const SCRIPT: &str = "vehicle-workshop-popups.luau";
pub const SOURCE: &str = include_str!("popups.luau");

pub fn door(ini: &str) -> bool {
    ini.lines()
        .take_while(|s| s.trim() != "[files]")
        .any(|s| s.trim() == "popup_headlights = door_dside_r")
}

pub fn enabled(ini: &str) -> bool {
    ini.lines()
        .take_while(|s| s.trim() != "[files]")
        .any(|s| s.trim() == "popup_headlights = true")
}

// Only allow package identifiers in the generated Luau string literals.
pub fn controller(names: &[(&str, bool)]) -> std::io::Result<String> {
    super::render(SOURCE, names.iter().copied())
}

#[cfg(test)]
#[test]
fn only_registered_models_enter_the_controller() {
    let script = controller(&[("alpha_gta5", false), ("beta_gta5", true)]).unwrap();
    for name in ["alpha_gta5", "beta_gta5"] {
        assert!(script.contains(name));
    }
    assert!(controller(&[("x\")\n--_gta5", false)]).is_err());
    assert!(door("[package]\npopup_headlights = door_dside_r\n[files]"));
    assert!(!door("[files]\npopup_headlights = door_dside_r"));
    assert!(!enabled("[files]\npopup_headlights = true"));
}
