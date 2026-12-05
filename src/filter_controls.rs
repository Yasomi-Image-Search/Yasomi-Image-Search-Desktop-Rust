use crate::AppWindow;
use yasomi_engine::filters::{MetadataFilters, Orientation};
pub fn active(filters: &MetadataFilters) -> bool {
    filters.min_width.is_some()
        || filters.min_height.is_some()
        || filters.orientation.is_some()
        || filters.min_aspect.is_some()
        || filters.max_aspect.is_some()
        || !filters.formats.is_empty()
        || !filters.media_types.is_empty()
        || filters.reusable_only
        || !filters.author_contains.is_empty()
        || filters.published_from.is_some()
        || filters.published_until.is_some()
}

fn number<T: std::str::FromStr>(value: &str, label: &str) -> Result<Option<T>, String> {
    let value = value.trim();
    if value.is_empty() {
        Ok(None)
    } else {
        value
            .parse()
            .map(Some)
            .map_err(|_| format!("Invalid {label}"))
    }
}
fn date(value: &str) -> Option<String> {
    (!value.trim().is_empty()).then(|| value.trim().to_owned())
}
pub fn read(ui: &AppWindow) -> Result<MetadataFilters, String> {
    let filters = MetadataFilters {
        min_width: number(&ui.get_filter_min_width(), "minimum width")?,
        min_height: number(&ui.get_filter_min_height(), "minimum height")?,
        orientation: match ui.get_filter_orientation().as_str() {
            "Portrait" => Some(Orientation::Portrait),
            "Landscape" => Some(Orientation::Landscape),
            "Square" => Some(Orientation::Square),
            _ => None,
        },
        min_aspect: number(&ui.get_filter_min_aspect(), "minimum width/height ratio")?,
        max_aspect: number(&ui.get_filter_max_aspect(), "maximum width/height ratio")?,
        formats: ui
            .get_filter_formats()
            .split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .collect(),
        media_types: match ui.get_filter_media_type().as_str() {
            "Image" => vec!["image".into()],
            "GIF" => vec!["gif".into()],
            _ => vec![],
        },
        reusable_only: ui.get_filter_reusable(),
        author_contains: ui.get_filter_author().trim().to_owned(),
        published_from: date(&ui.get_filter_published_from()),
        published_until: date(&ui.get_filter_published_until()),
    };
    filters.validate().map_err(|e| e.to_string())?;
    Ok(filters)
}
pub fn apply(ui: &AppWindow, filters: &MetadataFilters) {
    ui.set_filter_min_width(
        filters
            .min_width
            .map(|v| v.to_string())
            .unwrap_or_default()
            .into(),
    );
    ui.set_filter_min_height(
        filters
            .min_height
            .map(|v| v.to_string())
            .unwrap_or_default()
            .into(),
    );
    ui.set_filter_min_aspect(
        filters
            .min_aspect
            .map(|v| v.to_string())
            .unwrap_or_default()
            .into(),
    );
    ui.set_filter_max_aspect(
        filters
            .max_aspect
            .map(|v| v.to_string())
            .unwrap_or_default()
            .into(),
    );
    ui.set_filter_orientation(
        match filters.orientation {
            Some(Orientation::Portrait) => "Portrait",
            Some(Orientation::Landscape) => "Landscape",
            Some(Orientation::Square) => "Square",
            None => "Any orientation",
        }
        .into(),
    );
    ui.set_filter_media_type(
        if filters.media_types == ["image"] {
            "Image"
        } else if filters.media_types == ["gif"] {
            "GIF"
        } else {
            "Any reported type"
        }
        .into(),
    );
    ui.set_filter_formats(filters.formats.join(", ").into());
    ui.set_filter_reusable(filters.reusable_only);
    ui.set_filter_author(filters.author_contains.clone().into());
    ui.set_filter_published_from(filters.published_from.clone().unwrap_or_default().into());
    ui.set_filter_published_until(filters.published_until.clone().unwrap_or_default().into());
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn optional_numeric_inputs_are_explicit_and_never_accept_units() {
        assert_eq!(number::<u32>(" ", "width").unwrap(), None);
        assert_eq!(number::<u32>(" 1280 ", "width").unwrap(), Some(1280));
        assert!(number::<u32>("1280px", "width").is_err());
        assert_eq!(date(" 2024-02-29 ").as_deref(), Some("2024-02-29"));
    }
}
