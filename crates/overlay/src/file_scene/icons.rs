//! The pictures of what a pet can do with files: 16 by 16, dark purple lines with a light fill, like the buttons beside
//! a pet (`actions.rs`).

use super::Slot;
use tinyworld_backend::files::{Job, Kind};

macro_rules! icon {
    ($inner:literal) => {
        concat!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><g fill="none" stroke="#2a2340" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round">"##,
            $inner,
            "</g></svg>"
        )
    };
}

pub fn slot(slot: Slot) -> &'static str {
    match slot {
        Slot::More => icon!(
            r##"<g fill="#2a2340" stroke="none"><circle cx="3.2" cy="8" r="1.6"/><circle cx="8" cy="8" r="1.6"/><circle cx="12.8" cy="8" r="1.6"/></g>"##
        ),
        Slot::Do(work) => job(work),
    }
}

fn job(job: Job) -> &'static str {
    match job {
        // Four arrows towards the middle.
        Job::Sizes | Job::Shrink => icon!(
            r##"<rect x="5.6" y="5.6" width="4.8" height="4.8" rx="1" fill="#ffe3a0"/><path d="M1.8 1.8l2.6 2.6M4.6 2.2v2.4H2.2M14.2 1.8l-2.6 2.6M11.4 2.2v2.4h2.4M1.8 14.2l2.6-2.6M2.2 11.4h2.4v2.4M14.2 14.2l-2.6-2.6M13.8 11.4h-2.4v2.4" stroke-width="1.2"/>"##
        ),
        // A gem.
        Job::Light => icon!(
            r##"<path d="M4.7 2.6h6.6l3 3.9L8 13.9 1.7 6.5z" fill="#cfe3ff"/><path d="M1.9 6.5h12.2M8 13.7 5.7 6.5 8 2.8l2.3 3.7z" stroke-width="1"/>"##
        ),
        // Pressed flat.
        Job::Least => icon!(
            r##"<rect x="3.4" y="6.4" width="9.2" height="3.2" rx="1" fill="#ffd0c2"/><path d="M8 1.2v3M6.5 2.9 8 4.3l1.5-1.4M8 14.8v-3M6.5 13.1 8 11.7l1.5 1.4"/>"##
        ),
        // Two sliders.
        Job::Fit => icon!(
            r##"<path d="M1.9 5h12.2M1.9 11h12.2"/><circle cx="10.4" cy="5" r="2.1" fill="#ffe3a0"/><circle cx="5.6" cy="11" r="2.1" fill="#c9f0dc"/>"##
        ),
        // A box with a zip, and arrows that press it.
        Job::ShrinkZip => icon!(
            r##"<rect x="3" y="4.6" width="10" height="7" rx="1.2" fill="#ffd0c2"/><path d="M8 4.8v1.2M8 7.4v1.2M8 10v1.2M8 .9v2M6.9 2 8 3l1.1-1M8 15.1v-2M6.9 14 8 13l1.1 1"/>"##
        ),
        // A chat bubble.
        Job::Discord => icon!(
            r##"<path d="M2.4 4.4a1.8 1.8 0 0 1 1.8-1.8h7.6a1.8 1.8 0 0 1 1.8 1.8v4.8a1.8 1.8 0 0 1-1.8 1.8H8.4l-3 2.5V11H4.2a1.8 1.8 0 0 1-1.8-1.8z" fill="#cfd4ff"/><path d="M5.6 6.4v.9M10.4 6.4v.9" stroke-width="1.7"/>"##
        ),
        Job::Email => icon!(
            r##"<rect x="1.9" y="3.5" width="12.2" height="9" rx="1.4" fill="#cfe3ff"/><path d="M2.4 4.6 8 8.8l5.6-4.2"/>"##
        ),
        // Two arrows in a circle.
        Job::Convert => icon!(
            r##"<path d="M2.6 7a5.5 5.5 0 0 1 9.8-2.3M13.4 9a5.5 5.5 0 0 1-9.8 2.3"/><path d="M12.7 1.9v3H9.8M3.3 14.1v-3h2.9"/>"##
        ),
        Job::Turns | Job::Rotate => icon!(
            r##"<rect x="2.2" y="6.8" width="7.2" height="7" rx="1.1" fill="#c9f0dc"/><path d="M6 3.3h3.6a3.6 3.6 0 0 1 3.6 3.6v2.5M11.4 7.9l1.8 1.8 1.6-1.8"/>"##
        ),
        // Someone in front of a dashed background.
        Job::Cutout => icon!(
            r##"<rect x="1.9" y="1.9" width="12.2" height="12.2" rx="1.6" stroke-dasharray="1.7 2.1" stroke-width="1.1"/><circle cx="8" cy="6.2" r="2.1" fill="#ffc9dd"/><path d="M4.2 13.4a3.8 3.8 0 0 1 7.6 0z" fill="#ffc9dd"/>"##
        ),
        // A rubber stamp.
        Job::Stamp => icon!(
            r##"<path d="M6.6 8.6c.3-1.4-.9-2.3-.9-4a2.3 2.3 0 0 1 4.6 0c0 1.7-1.2 2.6-.9 4z" fill="#ffc9dd"/><path d="M3.4 11.4v-1.1a1.7 1.7 0 0 1 1.7-1.7h5.8a1.7 1.7 0 0 1 1.7 1.7v1.1zM3 13.9h10" fill="#ffc9dd"/>"##
        ),
        // Scissors.
        Job::Film | Job::Trim => icon!(
            r##"<circle cx="4.2" cy="11.9" r="2" fill="#c9f0dc"/><circle cx="11.8" cy="11.9" r="2" fill="#c9f0dc"/><path d="M5.3 10.2 11.4 2M10.7 10.2 4.6 2"/>"##
        ),
        // A letter between the corners of a scanner.
        Job::Text => icon!(
            r##"<path d="M1.9 4.7V3.2a1.3 1.3 0 0 1 1.3-1.3h1.5M11.3 1.9h1.5a1.3 1.3 0 0 1 1.3 1.3v1.5M14.1 11.3v1.5a1.3 1.3 0 0 1-1.3 1.3h-1.5M4.7 14.1H3.2a1.3 1.3 0 0 1-1.3-1.3v-1.5"/><path d="M5.1 5.4h5.8M8 5.4v5.6" stroke-width="1.7"/>"##
        ),
        // A loudspeaker.
        Job::Sound => icon!(
            r##"<path d="M2.2 6.2h2.4l3.4-3v9.6l-3.4-3H2.2z" fill="#d9c8ff"/><path d="M10.4 5.8a3.1 3.1 0 0 1 0 4.4M12.3 3.9a5.8 5.8 0 0 1 0 8.2"/>"##
        ),
        // Two sheets, one over the other.
        Job::Join => icon!(
            r##"<path d="M2.4 2.2h5.8v8.4H2.4z" fill="#fffaf0"/><path d="M6.4 5.4h4.4l2.8 2.7v5.8H6.4z" fill="#ffd0c2"/><path d="M8.4 10.4h3.2M8.4 12h2"/>"##
        ),
        // A box with a zip down the middle.
        Job::Zip => icon!(
            r##"<rect x="2.6" y="2.2" width="10.8" height="11.6" rx="1.5" fill="#ffe3a0"/><path d="M8 2.4v1.4M8 5.2v1.4M8 8v1M6.8 10h2.4v1.9H6.8z"/>"##
        ),
        // The same box with its number.
        Job::Seven => icon!(
            r##"<rect x="2.6" y="2.2" width="10.8" height="11.6" rx="1.5" fill="#c9f0dc"/><path d="M5.7 5.2h4.6L7.3 11" stroke-width="1.7"/>"##
        ),
        // A padlock.
        Job::Guard => icon!(
            r##"<path d="M4.9 7V5.1a3.1 3.1 0 0 1 6.2 0V7"/><rect x="2.9" y="7" width="10.2" height="7.1" rx="1.5" fill="#ffc9dd"/><path d="M8 9.8v1.6" stroke-width="1.7"/>"##
        ),
        // An open box, and an arrow out of it.
        Job::Unpack => icon!(
            r##"<path d="M2.8 8.2h10.4v4.4a1.5 1.5 0 0 1-1.5 1.5H4.3a1.5 1.5 0 0 1-1.5-1.5z" fill="#ffe3a0"/><path d="M2.8 8.2 1.4 6M13.2 8.2 14.6 6M8 11.2V1.9M5.4 4.4 8 1.8l2.6 2.6"/>"##
        ),
        // A folder with a spark.
        Job::Plan | Job::Tidy => icon!(
            r##"<path d="M1.8 4.3a1.1 1.1 0 0 1 1.1-1.1h2.7l1.5 1.6h4.2a1.1 1.1 0 0 1 1.1 1.1v5.9a1.1 1.1 0 0 1-1.1 1.1H2.9a1.1 1.1 0 0 1-1.1-1.1z" fill="#ffe3a0"/><path d="M12.9 1.2v2.6M11.6 2.5h2.6M4.4 9.9l1.4 1.3 2.9-2.9"/>"##
        ),
        Job::Undo => icon!(
            r##"<path d="M5.6 2.8 2.4 6l3.2 3.2" stroke-width="1.7"/><path d="M2.8 6h6.6a3.8 3.8 0 0 1 0 7.6H6.2" stroke-width="1.7"/>"##
        ),
    }
}

/// On the card before the picture of the file is there, and beside its name.
pub fn kind(kind: Kind) -> &'static str {
    match kind {
        Kind::Archive => job(Job::Zip),
        Kind::Picture => icon!(
            r##"<rect x="1.9" y="2.6" width="12.2" height="10.8" rx="1.4" fill="#cfe3ff"/><path d="M2.4 11.6l3.4-3.8 2.6 2.7 1.9-1.8 3.3 3.2" fill="#c9f0dc"/><circle cx="10.7" cy="5.8" r="1.1" fill="#ffe08a"/>"##
        ),
        Kind::Video => icon!(
            r##"<rect x="1.9" y="3" width="12.2" height="10" rx="1.6" fill="#ffc9dd"/><path d="M6.7 6v4l3.4-2z" fill="#2a2340"/>"##
        ),
        Kind::Audio => icon!(
            r##"<path d="M6.2 11.6V3.6l7-1.6v8M6.2 5.6l7-1.6"/><ellipse cx="4.4" cy="11.9" rx="2.1" ry="1.7" fill="#d9c8ff"/><ellipse cx="11.4" cy="10.3" rx="2.1" ry="1.7" fill="#d9c8ff"/>"##
        ),
        Kind::Folder => icon!(
            r##"<path d="M1.8 4.3a1.1 1.1 0 0 1 1.1-1.1h3.2l1.5 1.6h5.5a1.1 1.1 0 0 1 1.1 1.1v5.9a1.1 1.1 0 0 1-1.1 1.1H2.9a1.1 1.1 0 0 1-1.1-1.1z" fill="#ffe3a0"/>"##
        ),
        Kind::Pdf | Kind::Other => icon!(
            r##"<path d="M3.4 1.9h6l3.2 3.2v9H3.4z" fill="#fffaf0"/><path d="M9.2 2.1v3.2h3.2M5.4 8h5.2M5.4 10.2h5.2"/>"##
        ),
    }
}

/// Shows the letters of a password, or hides them again.
pub const EYE: &str = icon!(
    r##"<path d="M1.6 8S4 3.8 8 3.8 14.4 8 14.4 8 12 12.2 8 12.2 1.6 8 1.6 8z" fill="#cfe3ff"/><circle cx="8" cy="8" r="1.9" fill="#2a2340"/>"##
);
pub const NO_EYE: &str = icon!(
    r##"<path d="M1.6 8S4 3.8 8 3.8 14.4 8 14.4 8 12 12.2 8 12.2 1.6 8 1.6 8z"/><circle cx="8" cy="8" r="1.9"/><path d="M3 13.4 13 2.6" stroke-width="1.6"/>"##
);
pub const CHECK: &str =
    icon!(r##"<circle cx="8" cy="8" r="6.6" fill="#8fdcae"/><path d="M4.9 8.3l2.1 2.1 4.1-4.5" stroke-width="1.8"/>"##);
pub const ALERT: &str = icon!(
    r##"<circle cx="8" cy="8" r="6.6" fill="#ffc27a"/><path d="M8 4.6v4" stroke-width="1.8"/><path d="M8 11.3v.1" stroke-width="2"/>"##
);
/// A quarter turn to the left and one to the right.
pub const LEFT: &str = icon!(
    r##"<path d="M3.4 5.2A5.6 5.6 0 1 1 2.6 9.6" stroke-width="1.6"/><path d="M2.9 1.9v3.7h3.7" stroke-width="1.6"/>"##
);
pub const RIGHT: &str = icon!(
    r##"<path d="M12.6 5.2A5.6 5.6 0 1 0 13.4 9.6" stroke-width="1.6"/><path d="M13.1 1.9v3.7H9.4" stroke-width="1.6"/>"##
);
