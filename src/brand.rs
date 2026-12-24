//! The two editions: the private one with the teams' logos, and the public one (feature "public"), which has another
//! name and draws plain colored badges instead, because the logos and "NBA" are not ours to hand out.
//! With names of their own for files and windows, both can run side by side.

pub const PUBLIC: bool = cfg!(feature = "public");
pub const NAME: &str = if PUBLIC { "BallTaskbar" } else { "NBA Widget" };
/// For files, folders, windows and the like.
pub const ID: &str = if PUBLIC { "BallTaskbar" } else { "NbaWidget" };
