const DOCX_CONTENT_TYPE: &str =
    "application/vnd.openxmlformats-officedocument.wordprocessingml.document";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Format {
    PlainText,
    Html,
    Docx,
    Pdf,
}

impl Format {
    pub(super) fn detect(file_name: &str, content_type: &str) -> Option<Self> {
        Self::from_content_type(content_type).or_else(|| Self::from_extension(file_name))
    }

    fn from_content_type(content_type: &str) -> Option<Self> {
        let essence = content_type.split(';').next().unwrap_or_default();
        match essence.trim().to_ascii_lowercase().as_str() {
            "text/plain" => Some(Self::PlainText),
            "text/html" => Some(Self::Html),
            DOCX_CONTENT_TYPE => Some(Self::Docx),
            "application/pdf" => Some(Self::Pdf),
            _ => None,
        }
    }

    fn from_extension(file_name: &str) -> Option<Self> {
        let (_, extension) = file_name.rsplit_once('.')?;
        match extension.to_ascii_lowercase().as_str() {
            "txt" => Some(Self::PlainText),
            "html" | "htm" => Some(Self::Html),
            "docx" => Some(Self::Docx),
            "pdf" => Some(Self::Pdf),
            _ => None,
        }
    }
}

pub(super) fn charset_of(content_type: &str) -> Option<&str> {
    content_type
        .split(';')
        .skip(1)
        .filter_map(|parameter| parameter.split_once('='))
        .find(|(name, _)| name.trim().eq_ignore_ascii_case("charset"))
        .map(|(_, value)| value)
}

#[cfg(test)]
mod tests {
    use super::{Format, charset_of};

    #[test]
    fn content_type_wins_over_extension() {
        let detected = Format::detect("report.txt", "Application/PDF; name=report.txt");
        assert_eq!(detected, Some(Format::Pdf));
    }

    #[test]
    fn unknown_content_type_falls_back_to_extension() {
        let generic = "application/octet-stream";
        assert_eq!(Format::detect("a.TXT", generic), Some(Format::PlainText));
        assert_eq!(Format::detect("a.htm", generic), Some(Format::Html));
        assert_eq!(Format::detect("a.html", generic), Some(Format::Html));
        assert_eq!(Format::detect("a.docx", generic), Some(Format::Docx));
        assert_eq!(Format::detect("a.b.pdf", generic), Some(Format::Pdf));
    }

    #[test]
    fn other_types_are_not_detected() {
        assert_eq!(Format::detect("photo.png", "image/png"), None);
        assert_eq!(Format::detect("pdf", ""), None);
        assert_eq!(Format::detect("legacy.doc", "application/msword"), None);
    }

    #[test]
    fn charset_parameter_is_read_case_insensitively() {
        let content_type = "text/plain; format=flowed; CharSet=\"iso-8859-15\"";
        assert_eq!(charset_of(content_type), Some("\"iso-8859-15\""));
        assert_eq!(charset_of("text/plain"), None);
    }
}
