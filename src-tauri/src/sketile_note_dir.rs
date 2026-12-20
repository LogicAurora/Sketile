use platform_dirs::UserDirs;

pub fn get_skn_save_dir() -> std::path::PathBuf {
    let path = UserDirs::new().unwrap().document_dir.join("Sketile");
    if !path.exists() {
        std::fs::create_dir(&path).unwrap();
    }
    path
}
