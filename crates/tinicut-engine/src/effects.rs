//! Which effect descriptions a project may use.
//!
//! A clip's `effects` are GStreamer bin descriptions (`"videobalance saturation=0"`), and project files come from
//! anywhere. GStreamer's parser accepts any element with any property, so a shared project could name a `filesink`
//! that overwrites a file or a network source. Every description is checked here before `ges::Effect::new` sees it.

use anyhow::{Result, bail};

/// Elements an effect may use, with the properties it may set.
pub const ALLOWED: &[(&str, &[&str])] = &[
    ("videobalance", &["brightness", "contrast", "saturation", "hue"]),
    ("coloreffects", &["preset"]),
    ("videoflip", &["method", "video-direction"]),
    ("agingtv", &["scratch-lines", "color-aging", "dusts", "pits"]),
    ("gaussianblur", &["sigma"]),
    ("videoconvert", &[]),
    ("audioecho", &["delay", "intensity", "feedback", "max-delay"]),
    ("audioamplify", &["amplification"]),
    ("audiopanorama", &["panorama"]),
    ("audioconvert", &[]),
];

/// Most elements chained with `!` in one description.
pub const MAX_ELEMENTS: usize = 4;

/// Refuses a description unless it is a chain of allowed elements whose properties are allowed and whose values are
/// plain words or numbers (no quotes, caps, element references or other parser syntax).
pub fn check(description: &str) -> Result<()> {
    let elements: Vec<&str> = description.split('!').map(str::trim).collect();
    if elements.len() > MAX_ELEMENTS {
        bail!("effect `{description}`: at most {MAX_ELEMENTS} elements");
    }
    for element in elements {
        let mut words = element.split_whitespace();
        let Some(name) = words.next() else {
            bail!("effect `{description}`: an element is missing");
        };
        let Some((_, props)) = ALLOWED.iter().find(|(allowed, _)| *allowed == name) else {
            bail!("effect `{description}`: `{name}` is not an allowed effect");
        };
        for word in words {
            let Some((prop, value)) = word.split_once('=') else {
                bail!("effect `{description}`: `{word}` is not a property=value pair");
            };
            if !props.contains(&prop) {
                bail!("effect `{description}`: `{name}` has no allowed property `{prop}`");
            }
            if !is_plain_value(value) {
                bail!("effect `{description}`: `{prop}` must be a plain word or number");
            }
        }
    }
    Ok(())
}

/// Letters, digits, `.`, `_`, `+`, `-`: numbers (`0.15`, `-1`) and enum nicks (`horizontal-flip`).
fn is_plain_value(value: &str) -> bool {
    !value.is_empty()
        && value
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '+' | '-'))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn allows_the_effects_the_editor_offers_and_the_docs_show() {
        for ok in [
            "videobalance saturation=0",
            "videobalance brightness=0.15",
            "videobalance  contrast=1.5 saturation=1.6",
            "coloreffects preset=sepia",
            "videoflip method=horizontal-flip",
            "agingtv",
            "gaussianblur sigma=4",
            "gaussianblur sigma=-2",
            "audioecho delay=250000000 intensity=0.4 feedback=0.3",
            "videoconvert ! videobalance hue=0.5",
        ] {
            check(ok).unwrap_or_else(|e| panic!("{ok}: {e:#}"));
        }
    }

    #[test]
    fn refuses_elements_that_write_files_or_reach_the_network() {
        for bad in [
            "filesink location=/tmp/x",
            "videobalance ! filesink location=/tmp/x",
            "souphttpsrc location=http://example.com",
            "tcpclientsink host=10.0.0.1 port=80",
            "multifilesink location=/tmp/%d",
            "tee name=t",
            "videobalance saturation=0 ! t.",
        ] {
            assert!(check(bad).is_err(), "{bad} must be refused");
        }
    }

    #[test]
    fn refuses_properties_that_are_not_allowed() {
        assert!(check("videobalance location=/etc/passwd").is_err());
        assert!(check("videobalance name=x").is_err());
        assert!(check("agingtv saturation=0").is_err());
    }

    #[test]
    fn refuses_parser_syntax_in_values() {
        for bad in [
            "videobalance saturation=\"0\"",
            "videobalance saturation='0'",
            "videobalance saturation=(double)0",
            "videobalance saturation=0,1",
            "videobalance saturation=",
            "videobalance saturation=0;",
            "videobalance saturation=a/b",
            "videobalance saturation=0 {",
            "videobalance saturation",
        ] {
            assert!(check(bad).is_err(), "{bad} must be refused");
        }
    }

    #[test]
    fn refuses_empty_and_long_chains() {
        assert!(check("").is_err());
        assert!(check("!").is_err());
        assert!(check("videobalance !").is_err());
        assert!(check(&["agingtv"; MAX_ELEMENTS + 1].join(" ! ")).is_err());
    }
}
