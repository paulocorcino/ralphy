//! The pages the daemon serves, each at its own route.

/// A document the daemon serves at its own route. The shells' file names are
/// never URLs: a request for `index.html` itself is a 404, so the routes below
/// are the whole set of pages. The page code opens a torn-off window at its
/// route (`window.open("popup")` in `app.ts`, `"fence"` in `wb-console.ts`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Shell {
    /// The workbench desk, at `/`.
    Desk,
    /// A file tab torn off into its own window.
    Popup,
    /// A fence torn off into its own window.
    Fence,
}

impl Shell {
    pub(crate) const ALL: [Shell; 3] = [Shell::Desk, Shell::Popup, Shell::Fence];

    /// The URL path, without the leading `/`.
    pub(crate) fn route(self) -> &'static str {
        match self {
            Shell::Desk => "",
            Shell::Popup => "popup",
            Shell::Fence => "fence",
        }
    }

    /// The embedded file the route serves.
    pub(crate) fn file(self) -> &'static str {
        match self {
            Shell::Desk => "index.html",
            Shell::Popup => "detached.html",
            Shell::Fence => "detached-fence.html",
        }
    }
}
