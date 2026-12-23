//! Commands given to a pet, and chat with it. `assistant` turns a sentence into an action using `matching`, `system`
//! changes the volume or music, and `chat` asks Gemini through `gemini`, the only module here that uses the network.

pub mod assistant;
pub mod chat;
pub mod gemini;
pub mod matching;
pub mod system;
