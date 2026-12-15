//! Chromatic identities the backend knows about.

const IDENTITIES: [&str; 10] = [
    "monochrome",
    "command",
    "lime-carbon",
    "cereza-mantequilla",
    "coral-arena",
    "spotlight",
    "sentinel",
    "terminal",
    "blacklight",
    "titanium",
];

pub fn known(id: &str) -> bool {
    IDENTITIES.contains(&id)
}
