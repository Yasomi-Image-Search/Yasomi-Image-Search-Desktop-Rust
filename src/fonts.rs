pub fn initialize() -> Result<(), slint::PlatformError> {
    use slint::fontique_012::fontique;
    let mut collection = fontique::Collection::new(fontique::CollectionOptions {
        system_fonts: !std::env::args().any(|a| a == "--no-system-fonts"),
        ..Default::default()
    });
    let fonts = collection.register_fonts(
        fontique::Blob::new(std::sync::Arc::new(
            include_bytes!("../assets/fonts/NotoSans.ttf").to_vec(),
        )),
        None,
    );
    collection.set_generic_families(
        fontique::GenericFamily::SansSerif,
        fonts.iter().map(|(family_id, _)| *family_id),
    );
    slint::fontique_012::set_shared_collection(collection)
}
