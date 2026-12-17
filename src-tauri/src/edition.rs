//! The studio's name and the folders that follow from it.

/// The product's name, as its window says it; also its folder under `%LOCALAPPDATA%`, where its work is kept.
pub const NAME: &str = "Data Studio";

/// Its settings folder under `%APPDATA%`: the identifier in `tauri.conf.json`.
pub const SETTINGS_FOLDER: &str = "dev.datastudio.app";

#[cfg(test)]
mod tests {
    use super::*;

    fn config() -> serde_json::Value {
        serde_json::from_str(include_str!("../tauri.conf.json")).unwrap_or_default()
    }

    #[test]
    fn the_settings_folder_is_the_configs_identifier() {
        assert_eq!(config()["identifier"], SETTINGS_FOLDER);
    }

    #[test]
    fn the_name_is_the_product_name_and_window_title() {
        let config = config();
        assert_eq!(config["productName"], NAME);
        assert_eq!(config["app"]["windows"][0]["title"], NAME);
    }
}
