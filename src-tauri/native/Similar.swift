import Foundation

/// What the grouping needs to know about one open window. Titles are left out on purpose: groups
/// are about similar apps, and shared title words ("Claude") joined windows that were not alike.
struct WindowInfo {
    let app: String
    let bundleID: String
    /// The app's own category, e.g. "public.app-category.social-networking".
    var category = ""
}

/// Windows that look like they belong together. `members` are indexes into the list given to `Similar`.
struct Suggestion: Equatable {
    let name: String
    let members: [Int]
}

/// Groups open windows by similar apps. No system calls, no network.
enum Similar {
    /// Four windows still fit as quarters.
    static let maxWindows = 4
    static let maxSuggestions = 3

    /// `windows` come front to back, and groups keep that order. A window is in at most one group.
    /// The same kind of app comes first, then several windows of one app.
    static func suggestions(for windows: [WindowInfo]) -> [Suggestion] {
        var free = Set(windows.indices)
        var result: [Suggestion] = []
        for key in [{ kind(of: $0) }, { $0.app }] as [(WindowInfo) -> String?] {
            var seen: [String] = []
            for i in windows.indices {
                guard free.contains(i), let name = key(windows[i]), !seen.contains(name) else { continue }
                seen.append(name)
                let members = Array(windows.indices.filter { free.contains($0) && key(windows[$0]) == name }
                    .prefix(maxWindows))
                guard members.count > 1 else { continue }
                result.append(Suggestion(name: name, members: members))
                free.subtract(members)
            }
        }
        return Array(result.prefix(maxSuggestions))
    }

    static func kind(of window: WindowInfo) -> String? {
        let id = window.bundleID.lowercased()
        if let known = kinds.first(where: { $0.ids.contains { id.hasPrefix($0) } }) { return known.name }
        return categories[window.category]
    }

    /// Apps whose own category is missing or too broad to be useful.
    private static let kinds: [(name: String, ids: [String])] = [
        ("Web", ["com.brave.browser", "com.apple.safari", "com.google.chrome", "org.mozilla.firefox",
                 "com.microsoft.edgemac", "company.thebrowser", "com.operasoftware", "com.vivaldi"]),
        ("Code", ["com.apple.terminal", "com.apple.dt.xcode", "com.googlecode.iterm2", "com.microsoft.vscode",
                  "com.mitchellh.ghostty", "dev.warp", "dev.zed", "com.todesktop.230313mzl4w4u92"]),
        ("Chat", ["com.apple.mobilesms", "com.hnc.discord", "com.tinyspeck.slackmacgap", "net.whatsapp",
                  "ru.keepcoder.telegram", "com.microsoft.teams", "us.zoom"]),
        ("Writing", ["com.apple.notes", "com.apple.textedit", "com.apple.iwork.pages", "com.microsoft.word", "md.obsidian"]),
    ]

    private static let categories = [
        "public.app-category.developer-tools": "Code",
        "public.app-category.social-networking": "Chat",
        "public.app-category.graphics-design": "Design",
        "public.app-category.photography": "Design",
        "public.app-category.music": "Media",
        "public.app-category.video": "Media",
        "public.app-category.entertainment": "Media",
        "public.app-category.finance": "Money",
    ]
}
