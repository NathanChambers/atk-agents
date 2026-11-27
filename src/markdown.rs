use pulldown_cmark::{CowStr, Event, Options, Parser, Tag, TagEnd, html};

pub struct Links<'a> {
    pub image: &'a dyn Fn(&str) -> Option<String>,
    pub document: &'a dyn Fn(&str) -> Option<String>,
    pub audio: &'a dyn Fn(&str) -> Option<String>,
    pub recording: &'a dyn Fn(&str) -> Option<String>,
}

pub fn render(text: &str, links: &Links) -> String {
    let options = Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS;
    let mut parser = Parser::new_ext(text, options);
    let mut events = Vec::new();
    while let Some(event) = parser.next() {
        match event {
            Event::Html(raw) | Event::InlineHtml(raw) => events.push(Event::Text(raw)),
            Event::Start(Tag::Image { link_type, dest_url, title, id }) => {
                if let Some(audio) = (links.audio)(&dest_url) {
                    let label = image_label(&mut parser);
                    events.push(Event::InlineHtml(CowStr::from(audio_html(&audio, &label, None))));
                    continue;
                }

                let image = image_url(&dest_url, links);
                if let Some(recording) = (links.recording)(&dest_url) {
                    let label = image_label(&mut parser);
                    events.push(Event::InlineHtml(CowStr::from(audio_html(&recording, &label, Some(&image)))));
                    continue;
                }
                events.push(Event::Start(Tag::Image { link_type, dest_url: image, title, id }));
            }
            Event::Start(Tag::Link { link_type, dest_url, title, id }) => {
                let dest_url = link_url(&dest_url, links);
                events.push(Event::Start(Tag::Link { link_type, dest_url, title, id }));
            }
            other => events.push(other),
        }
    }

    let mut html = String::new();
    html::push_html(&mut html, events.into_iter());
    html
}

fn image_label(parser: &mut Parser) -> String {
    let mut label = String::new();
    for event in parser.by_ref() {
        match event {
            Event::End(TagEnd::Image) => break,
            Event::Text(text) | Event::Code(text) => label.push_str(&text),
            _ => {}
        }
    }
    label
}

fn audio_html(source: &str, label: &str, spectrogram: Option<&str>) -> String {
    let mut html = format!("<figure class=\"audio\"><figcaption>{}</figcaption><audio controls preload=\"none\" src=\"{}\"></audio>", escape(label), escape(source));
    if let Some(image) = spectrogram {
        html.push_str(&format!("<details><summary>Spectrogram</summary><img src=\"{}\" alt=\"{}\"></details>", escape(image), escape(label)));
    }
    html.push_str("</figure>");
    html
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;").replace('\'', "&#39;")
}

fn image_url(source: &str, links: &Links) -> CowStr<'static> {
    if is_web(source) == true {
        return CowStr::from(source.to_owned());
    }
    let resolved = (links.image)(source);
    CowStr::from(resolved.unwrap_or_default())
}

fn link_url(target: &str, links: &Links) -> CowStr<'static> {
    if is_web(target) == true || target.starts_with('#') {
        return CowStr::from(target.to_owned());
    }

    if let Some(document) = (links.document)(target) {
        return CowStr::from(format!("#doc:{document}"));
    }

    if let Some(image) = (links.image)(target) {
        return CowStr::from(image);
    }
    CowStr::from("")
}

fn is_web(url: &str) -> bool {
    let lower = url.trim().to_ascii_lowercase();
    lower.starts_with("https://") || lower.starts_with("http://") || lower.starts_with("mailto:")
}

pub fn percent_encode(text: &str) -> String {
    let mut encoded = String::new();
    for byte in text.bytes() {
        let unreserved = byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~' | b'/');
        if unreserved == true {
            encoded.push(byte as char);
            continue;
        }
        encoded.push_str(&format!("%{byte:02X}"));
    }
    encoded
}

pub fn percent_decode(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] != b'%' {
            decoded.push(bytes[index]);
            index += 1;
            continue;
        }

        let hex = std::str::from_utf8(bytes.get(index + 1..index + 3)?).ok()?;
        decoded.push(u8::from_str_radix(hex, 16).ok()?);
        index += 3;
    }
    String::from_utf8(decoded).ok()
}
