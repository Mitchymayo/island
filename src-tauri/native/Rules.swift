import Foundation

/// What Island would call a document and where it would put it. `folder` is a folder
/// name inside Documents; nil means rename in place.
struct Naming: Equatable, Codable {
    let name: String
    let folder: String?
    let year: Int
}

/// Names and files documents from their text. No file access here, so it can be checked
/// without touching the disk.
enum Rules {
    /// Kinds in order of preference when two score the same. Each has the phrases that
    /// mark it and the Documents folder it belongs in.
    static let kinds: [(name: String, folder: String, phrases: [String])] = [
        ("Credit Report", "Finances", ["credit report", "credit file", "credit score"]),
        ("Pay Stub", "Finances", ["pay stub", "earnings statement", "net pay", "pay period"]),
        ("Tax Form", "Finances", ["wage and tax statement", "form w-2", "form 1099", "form 1098", "form 1040"]),
        ("Invoice", "Receipts and Invoices", ["invoice"]),
        ("Receipt", "Receipts and Invoices", ["receipt", "order confirmation", "payment received"]),
        ("Statement", "Finances", ["statement period", "account statement", "statement date", "billing statement", "statement balance"]),
        ("Handbook", "Manuals", ["handbook"]),
        ("Manual", "Manuals", ["user manual", "owner's manual", "user guide", "instruction manual"]),
        ("Lease", "Contracts", ["lease agreement", "rental agreement"]),
        ("Resume", "Resumes", ["curriculum vitae", "professional summary", "work experience"]),
    ]

    /// Senders worth putting in a file name, with the short form to use.
    static let senders: [(match: String, short: String)] = [
        ("experian", "Experian"), ("equifax", "Equifax"), ("transunion", "TransUnion"),
        ("department of veterans affairs", "VA"), ("internal revenue service", "IRS"),
        ("capital one", "Capital One"), ("wells fargo", "Wells Fargo"), ("bank of america", "Bank of America"),
        ("navy federal", "Navy Federal"), ("usaa", "USAA"), ("american express", "American Express"),
        ("jpmorgan chase", "Chase"), ("discover bank", "Discover"), ("paypal", "PayPal"),
        ("progressive insurance", "Progressive"), ("geico", "GEICO"), ("state farm", "State Farm"),
        ("verizon", "Verizon"), ("t-mobile", "T-Mobile"), ("at&t", "AT&T"), ("cox communications", "Cox"),
        ("amazon", "Amazon"), ("walmart", "Walmart"), ("best buy", "Best Buy"), ("home depot", "Home Depot"),
        ("costco", "Costco"), ("fiverr", "Fiverr"), ("vercel", "Vercel"), ("anthropic", "Anthropic"),
        ("github", "GitHub"), ("spotify", "Spotify"), ("netflix", "Netflix"), ("adobe", "Adobe"),
    ]

    /// Words that say nothing about which document this is.
    static let filler: Set<String> = [
        "invoice", "receipt", "statement", "report", "creditreport", "credit", "document", "doc", "scan", "scanned",
        "file", "download", "untitled", "img", "image", "photo", "screenshot", "copy", "final", "new", "pdf", "form",
        "attachment", "export", "output", "print", "page", "annual", "the", "of", "my",
    ]

    /// "creditReport_6348568622" becomes ["credit", "report", "6348568622"].
    static func words(in stem: String) -> [String] {
        var spaced = ""
        var previous: Character = " "
        for c in stem {
            if (c.isUppercase && previous.isLowercase) || (c.isNumber != previous.isNumber) { spaced.append(" ") }
            spaced.append(c.isLetter || c.isNumber ? c : " ")
            previous = c
        }
        return spaced.lowercased().split(separator: " ").map(String.init)
    }

    /// True when the name alone would not tell two such files apart.
    static func isVague(_ stem: String) -> Bool {
        !words(in: stem).contains { w in w.count >= 3 && w.contains(where: \.isLetter) && !filler.contains(w) }
    }

    static func kind(text: String, stem: String) -> (name: String, folder: String)? {
        let name = words(in: stem).joined(separator: " ")
        var best: (score: Int, name: String, folder: String)?
        for k in kinds {
            var score = 0
            for p in k.phrases {
                score += count(of: p, in: text)
                if name.contains(p) { score += 3 }
            }
            // One passing mention is not enough: a contract that says "invoice" once is
            // not an invoice. The words have to be near the top, repeated, or in the name.
            let top = k.phrases.contains { String(text.prefix(500)).contains($0) }
            guard score >= 2 || top else { continue }
            if score > (best?.score ?? 0) { best = (score, k.name, k.folder) }
        }
        return best.map { ($0.name, $0.folder) }
    }

    /// Only the top of the first page counts, where a letterhead is: the first 300
    /// characters. Further down, a bank statement names every shop its owner paid.
    static func sender(text: String) -> String? {
        let head = String(text.prefix(300))
        var best: (count: Int, short: String)?
        for s in senders {
            let n = count(of: s.match, in: head)
            if n > (best?.count ?? 0) { best = (n, s.short) }
        }
        return best?.short
    }

    private static func count(of phrase: String, in text: String) -> Int {
        var n = 0
        var from = text.startIndex
        while let r = text.range(of: phrase, range: from..<text.endIndex) {
            // Whole words only, so "invoice" does not count inside "invoiced" twice over.
            let before = r.lowerBound == text.startIndex ? " " : text[text.index(before: r.lowerBound)]
            if !before.isLetter { n += 1 }
            from = r.upperBound
        }
        return n
    }

    static let months = ["jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec"]

    /// The document's own date: one that follows a label such as "Invoice date" wins,
    /// then the first date in the text. Birth dates and due dates are passed over.
    static func date(in text: String, latest: (y: Int, m: Int, d: Int)) -> (y: Int, m: Int, d: Int)? {
        let monthNames = "jan(?:uary)?|feb(?:ruary)?|mar(?:ch)?|apr(?:il)?|may|june?|july?|aug(?:ust)?|sep(?:t(?:ember)?)?|oct(?:ober)?|nov(?:ember)?|dec(?:ember)?"
        let patterns: [(String, (NSTextCheckingResult, NSString) -> (Int, Int, Int)?)] = [
            // [0-9], not \d: \d also matches digits from other scripts, which Int() cannot read.
            ("\\b([0-9]{4})-([0-9]{2})-([0-9]{2})\\b", { m, s in
                guard let y = n(m, s, 1), let mo = n(m, s, 2), let d = n(m, s, 3) else { return nil }
                return (y, mo, d)
            }),
            ("\\b([0-9]{1,2})/([0-9]{1,2})/([0-9]{4})\\b", { m, s in
                guard let y = n(m, s, 3), let mo = n(m, s, 1), let d = n(m, s, 2) else { return nil }
                return (y, mo, d)
            }),
            ("\\b(\(monthNames))\\.?\\s+([0-9]{1,2})(?:st|nd|rd|th)?,?\\s+([0-9]{4})\\b", { m, s in
                guard let mo = months.firstIndex(of: String(s.substring(with: m.range(at: 1)).prefix(3))),
                      let y = n(m, s, 3), let d = n(m, s, 2) else { return nil }
                return (y, mo + 1, d)
            }),
            ("\\b([0-9]{1,2})\\s+(\(monthNames))\\.?,?\\s+([0-9]{4})\\b", { m, s in
                guard let mo = months.firstIndex(of: String(s.substring(with: m.range(at: 2)).prefix(3))),
                      let y = n(m, s, 3), let d = n(m, s, 1) else { return nil }
                return (y, mo + 1, d)
            }),
        ]
        let ns = text as NSString
        // A document cannot be dated after the day it was saved (a week of slack for clocks
        // and time zones), which rules out "next bill" and renewal dates.
        let limit = latest.y * 372 + latest.m * 31 + latest.d + 7
        var found: [(at: Int, date: (Int, Int, Int), labelled: Bool)] = []
        for (pattern, read) in patterns {
            guard let re = try? NSRegularExpression(pattern: pattern) else { continue }
            for m in re.matches(in: text, range: NSRange(location: 0, length: ns.length)) {
                guard let d = read(m, ns), d.0 >= 2000, (1...12).contains(d.1), (1...31).contains(d.2),
                      d.0 * 372 + d.1 * 31 + d.2 <= limit else { continue }
                let lead = ns.substring(with: NSRange(location: max(0, m.range.location - 28), length: min(28, m.range.location)))
                if ["birth", "dob", "due", "expir", "next", "renew", "valid"].contains(where: lead.contains) { continue }
                let labelled = lead.range(of: "\\b(date|dated|issued|generated|printed)\\b", options: .regularExpression) != nil
                found.append((m.range.location, d, labelled))
            }
        }
        found.sort { $0.at < $1.at }
        return (found.first { $0.labelled } ?? found.first).map { ($0.date.0, $0.date.1, $0.date.2) }
    }

    private static func n(_ m: NSTextCheckingResult, _ s: NSString, _ group: Int) -> Int? {
        Int(s.substring(with: m.range(at: group)))
    }

    /// The first line that reads like a title, for documents with no known kind or sender.
    static func title(in original: String) -> String? {
        for line in original.split(whereSeparator: \.isNewline).prefix(8) {
            let words = line.split(separator: " ").filter { $0.contains(where: \.isLetter) }
            guard (2...8).contains(words.count), line.count <= 60 else { continue }
            let clean = line.filter { $0.isLetter || $0.isNumber || $0 == " " || $0 == "-" || $0 == "&" }
            return clean.split(separator: " ").prefix(6).joined(separator: " ")
        }
        return nil
    }

    /// The name and folder for a document, or nil to leave it alone. `text` is what was read
    /// from the file. `fileDate` is used when the text has no date of its own.
    static func propose(fileName: String, text: String?, fileDate: (y: Int, m: Int, d: Int)) -> Naming? {
        let ext = (fileName as NSString).pathExtension
        let stem = (fileName as NSString).deletingPathExtension
        let original = String((text ?? "").prefix(6000))
        let lower = original.lowercased()
        let kind = kind(text: lower, stem: stem)
        let day = date(in: lower, latest: fileDate) ?? fileDate
        let stamp = String(format: "%04d-%02d-%02d", day.y, day.m, day.d)

        var label: String
        if isVague(stem) {
            let parts = [sender(text: lower), kind?.name].compactMap { $0 }
            // A title is only trusted from a document. The first words in a picture are
            // usually whatever was on screen.
            let fallback = ext.lowercased() == "pdf" ? title(in: original) : nil
            guard let found = parts.isEmpty ? fallback : parts.joined(separator: " ") else { return nil }
            label = found
        } else {
            // A clear name is kept. Without a known kind there is nowhere better to put it.
            guard kind != nil else { return nil }
            label = stem
            if label.range(of: "^\\d{4}-\\d{2}-\\d{2} ", options: .regularExpression) != nil { label = String(label.dropFirst(11)) }
        }
        label = label.replacingOccurrences(of: "/", with: "-").replacingOccurrences(of: ":", with: "-")
        let name = "\(stamp) \(label)" + (ext.isEmpty ? "" : ".\(ext)")
        return Naming(name: name, folder: kind?.folder, year: day.y)
    }
}

/// Matches an installer file to an app that is already installed.
enum Installers {
    static func key(_ s: String) -> String { String(s.lowercased().filter { $0.isLetter || $0.isNumber }) }

    /// The installed app this installer is for, by name. The app's name has to be the
    /// first word or words of the file name: "obs-studio-33.dmg" is OBS, and
    /// "Bambu_Studio_mac.dmg" is BambuStudio, but "jobs-list.dmg" is not OBS.
    static func installedApp(forInstaller fileName: String, apps: [String]) -> String? {
        let ext = (fileName as NSString).pathExtension.lowercased()
        guard ext == "dmg" || ext == "pkg" else { return nil }
        let words = Rules.words(in: (fileName as NSString).deletingPathExtension)
        var starts: Set<String> = []
        var joined = ""
        for w in words.prefix(4) { joined += w; starts.insert(joined) }
        var best: String?
        for app in apps {
            let k = key(app)
            guard k.count >= 3, starts.contains(k) else { continue }
            if k.count > key(best ?? "").count { best = app }
        }
        return best
    }
}
