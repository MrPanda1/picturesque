//! Reading culling decisions from XMP sidecars other tools wrote
//! (ADR-0009). Picturesque no longer writes sidecars: decisions live in
//! the catalog.
//!
//! Properties read:
//!
//! | Property | Value | Written by |
//! |---|---|---|
//! | `xmp:Rating` | stars 0–5, or −1 when rejected | darktable, Lightroom, Bridge |
//! | `digiKam:PickLabel` | 3 pick, 1 reject, 0 none | digiKam |
//! | `picturesque:Flag`, `picturesque:Stars` | flag and stars | earlier Picturesque versions |

use std::collections::HashMap;

use picturesque_core::decision::{Decision, Flag, Rating};
use quick_xml::Reader;
use quick_xml::events::{BytesStart, Event};

pub const NS_XMP: &str = "http://ns.adobe.com/xap/1.0/";
pub const NS_DIGIKAM: &str = "http://www.digikam.org/ns/1.0/";
pub const NS_PICTURESQUE: &str = "https://github.com/denyszorinets/picturesque/ns/1.0/";

/// Simple properties a decision is read from: (namespace, local name).
const OWNED: &[(&str, &str)] = &[
    (NS_XMP, "Rating"),
    (NS_DIGIKAM, "PickLabel"),
    (NS_PICTURESQUE, "Flag"),
    (NS_PICTURESQUE, "Stars"),
];

/// A sidecar could not be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct XmpError(pub String);

impl std::fmt::Display for XmpError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "XMP sidecar: {}", self.0)
    }
}

impl std::error::Error for XmpError {}

fn err(e: impl std::fmt::Display) -> XmpError {
    XmpError(e.to_string())
}

/// Namespace scopes while streaming: each element pushes its bindings.
#[derive(Default)]
struct Scopes(Vec<HashMap<String, String>>);

impl Scopes {
    fn push(&mut self, start: &BytesStart<'_>) -> Result<(), XmpError> {
        let mut scope = HashMap::new();
        for attr in start.attributes() {
            let attr = attr.map_err(err)?;
            let key = attr.key.as_ref();
            let value = attr
                .normalized_value(quick_xml::XmlVersion::Implicit1_0)
                .map_err(err)?
                .into_owned();
            if key == "xmlns" {
                scope.insert(String::new(), value);
            } else if let Some(prefix) = key.strip_prefix("xmlns:") {
                scope.insert(prefix.to_owned(), value);
            }
        }
        self.0.push(scope);
        Ok(())
    }

    fn pop(&mut self) {
        self.0.pop();
    }

    fn lookup(&self, prefix: &str) -> Option<&str> {
        self.0
            .iter()
            .rev()
            .find_map(|s| s.get(prefix))
            .map(String::as_str)
    }

    /// Resolves `prefix:local` (attributes without a prefix have no namespace).
    fn resolve<'n>(&self, qname: &'n str) -> Option<(&str, &'n str)> {
        let (prefix, local) = qname.split_once(':')?;
        Some((self.lookup(prefix)?, local))
    }
}

/// A decision read from a sidecar written by any tool. `None` when the
/// sidecar records none of the properties we understand.
pub fn read_decision(text: &str) -> Result<Option<Decision>, XmpError> {
    let mut reader = Reader::from_str(text);
    let mut scopes = Scopes::default();
    let mut values: HashMap<(&'static str, &'static str), String> = HashMap::new();
    let mut current: Option<(&'static str, &'static str)> = None;

    let record = |scopes: &Scopes,
                  start: &BytesStart<'_>,
                  values: &mut HashMap<_, _>|
     -> Result<(), XmpError> {
        for attr in start.attributes() {
            let attr = attr.map_err(err)?;
            let key = attr.key.as_ref();
            if let Some((ns, local)) = scopes.resolve(key)
                && let Some(owned) = OWNED.iter().find(|(n, l)| *n == ns && *l == local)
            {
                values.insert(
                    *owned,
                    attr.normalized_value(quick_xml::XmlVersion::Implicit1_0)
                        .map_err(err)?
                        .into_owned(),
                );
            }
        }
        Ok(())
    };

    loop {
        match reader.read_event().map_err(err)? {
            Event::Eof => break,
            Event::Start(start) => {
                scopes.push(&start)?;
                record(&scopes, &start, &mut values)?;
                let qname = start.name();
                let name = qname.as_ref();
                current = scopes.resolve(name).and_then(|(ns, local)| {
                    OWNED.iter().find(|(n, l)| *n == ns && *l == local).copied()
                });
            }
            Event::Empty(start) => {
                scopes.push(&start)?;
                record(&scopes, &start, &mut values)?;
                scopes.pop();
            }
            Event::Text(text) => {
                if let Some(owned) = current {
                    values.insert(owned, text.xml10_content().trim().to_owned());
                }
            }
            Event::End(_) => {
                current = None;
                scopes.pop();
            }
            _ => {}
        }
    }

    let get = |ns, local| values.get(&(ns, local)).map(String::as_str);
    // Our own properties are exact; otherwise interpret the others' fields.
    if let (Some(flag), Some(stars)) = (get(NS_PICTURESQUE, "Flag"), get(NS_PICTURESQUE, "Stars"))
        && let (Some(flag), Ok(stars)) = (Flag::from_name(flag), stars.parse::<u8>())
        && let Some(rating) = Rating::new(stars)
    {
        return Ok(Some(Decision { flag, rating }));
    }
    let rating: Option<i32> = get(NS_XMP, "Rating")
        .and_then(|r| r.parse::<f64>().ok())
        .map(|r| r.round() as i32);
    let pick: Option<i32> = get(NS_DIGIKAM, "PickLabel").and_then(|p| p.parse().ok());
    if rating.is_none() && pick.is_none() {
        return Ok(None);
    }
    let flag = match (rating, pick) {
        (Some(r), _) if r < 0 => Flag::Reject,
        (_, Some(1)) => Flag::Reject,
        (_, Some(3)) => Flag::Pick,
        _ => Flag::Unflagged,
    };
    let stars = rating.filter(|r| *r > 0).map_or(0, |r| r.min(5) as u8);
    Ok(Some(Decision {
        flag,
        rating: Rating::new(stars).unwrap_or_default(),
    }))
}

/// [`SidecarStore`] on the file system.
///
/// [`SidecarStore`]: picturesque_app::ports::sidecars::SidecarStore
#[derive(Debug, Default, Clone, Copy)]
pub struct XmpSidecars;

impl picturesque_app::ports::sidecars::SidecarStore for XmpSidecars {
    fn read(&self, path: &std::path::Path) -> Result<Option<Decision>, String> {
        let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
        read_decision(&text).map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(flag: Flag, stars: u8) -> Decision {
        Decision {
            flag,
            rating: Rating::new(stars).unwrap(),
        }
    }

    #[test]
    fn reads_decisions_written_by_other_tools() {
        let rejected = r#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description xmlns:xmp="http://ns.adobe.com/xap/1.0/" xmp:Rating="-1"/></rdf:RDF></x:xmpmeta>"#;
        let digikam_pick = r#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description xmlns:digiKam="http://www.digikam.org/ns/1.0/" xmlns:xmp="http://ns.adobe.com/xap/1.0/" digiKam:PickLabel="3" xmp:Rating="4"/></rdf:RDF></x:xmpmeta>"#;
        let nothing = r#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description/></rdf:RDF></x:xmpmeta>"#;

        assert_eq!(read_decision(rejected).unwrap(), Some(d(Flag::Reject, 0)));
        assert_eq!(read_decision(digikam_pick).unwrap(), Some(d(Flag::Pick, 4)));
        assert_eq!(read_decision(nothing).unwrap(), None);
    }

    #[test]
    fn element_form_properties_with_other_prefixes_are_read() {
        let lightroom = r#"<x:xmpmeta xmlns:x="adobe:ns:meta/">
 <rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
  <rdf:Description rdf:about="" xmlns:xap="http://ns.adobe.com/xap/1.0/">
   <xap:Rating>3</xap:Rating>
  </rdf:Description>
 </rdf:RDF>
</x:xmpmeta>"#;

        assert_eq!(
            read_decision(lightroom).unwrap(),
            Some(d(Flag::Unflagged, 3))
        );
    }

    #[test]
    fn broken_files_are_errors() {
        assert!(read_decision("<a><b></a>").is_err());
    }
}
