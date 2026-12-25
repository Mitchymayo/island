import Foundation

// Checks the list of other files, Move to Trash and Undo on a scratch folder. Run by build.sh.
// The one file it moves to the real Trash is taken back out by the Undo check.
var failures = 0
func expect<T: Equatable>(_ got: T, _ want: T, _ what: String) {
    if got != want { failures += 1; print("✗ \(what): got \(got), wanted \(want)") }
}
let fm = FileManager.default
let root = fm.temporaryDirectory.appendingPathComponent("shipyard-check-\(UUID().uuidString)")
let downloads = root.appendingPathComponent("Downloads")
try! fm.createDirectory(at: downloads.appendingPathComponent("a folder"), withIntermediateDirectories: true)
func put(_ name: String, _ text: String = "x") {
    usleep(20_000) // so arrival times differ
    try! Data(text.utf8).write(to: downloads.appendingPathComponent(name))
}
for name in ["clip.mp4", "shot.png", "half.zip.crdownload", ".hidden", "offered.pdf", "last.txt"] { put(name) }
let yard = Yard(downloads: downloads, documents: root.appendingPathComponent("Documents"), appFolders: [],
                stateFile: root.appendingPathComponent("state/state.json"))
let offer = Proposal(file: downloads.appendingPathComponent("offered.pdf"), key: "k", name: "new.pdf")
func names() -> [String] { yard.others(than: [offer]).map(\.file.lastPathComponent) }

expect(names(), ["last.txt", "shot.png", "clip.mp4", "a folder"], "newest first, without offers, hidden files and unfinished downloads")

let clip = yard.others(than: []).first { $0.file.lastPathComponent == "clip.mp4" }!
try! yard.trash(clip)
expect(names().contains("clip.mp4"), false, "a trashed file leaves the list")
expect(yard.history.first?.trashed, true, "the move is recorded")
try! yard.undo(yard.history[0])
expect(names().contains("clip.mp4"), true, "undo brings the file back")
expect(yard.history.count, 0, "an undone move leaves the record")

let shot = yard.others(than: []).first { $0.file.lastPathComponent == "shot.png" }!
put("shot.png", "another file with the same name")
expect((try? yard.trash(shot)) == nil, true, "a file replaced since the list was made is not trashed")
expect(names().contains("shot.png"), true, "the replacement is still there")

// Keeping: each kind has a folder beside Documents; kinds with no clear home have none.
for name in ["a.pdf", "b.docx", "c.xlsx", "d.txt", "e.mov", "f.mp3", "g.jpg", "h.zip", "i.dmg", "j.swift"] { put(name) }
func item(_ name: String) -> Item { yard.others(than: []).first { $0.file.lastPathComponent == name }! }
func home(_ name: String) -> String { yard.home(for: item(name))?.lastPathComponent ?? "-" }
expect(["a.pdf", "b.docx", "c.xlsx", "d.txt"].map(home), Array(repeating: "Documents", count: 4), "documents go to Documents")
expect(["clip.mp4", "e.mov", "f.mp3", "g.jpg"].map(home), ["Movies", "Movies", "Music", "Pictures"], "media go by kind")
expect(["h.zip", "i.dmg", "j.swift", "a folder"].map(home), ["-", "-", "-", "-"], "no guess for archives, installers, code and folders")
try! fm.createDirectory(at: root.appendingPathComponent("Videos"), withIntermediateDirectories: true)
expect(home("clip.mp4"), "Videos", "a Videos folder is used when there is one")
try! Data("already here".utf8).write(to: root.appendingPathComponent("Videos/clip.mp4"))
expect(try! yard.keep(item("clip.mp4")).lastPathComponent, "clip 2.mp4", "keeping never overwrites a file")
expect(names().contains("clip.mp4"), false, "a kept file leaves Downloads")
try! yard.undo(yard.history[0])
expect(names().contains("clip.mp4"), true, "undo brings a kept file back")

// Extra copies: only files with exactly the same contents, and one copy always stays.
let dupes = root.appendingPathComponent("dupes")
let dl = dupes.appendingPathComponent("Downloads")
try! fm.createDirectory(at: dl, withIntermediateDirectories: true)
func drop(_ name: String, _ text: String, age: TimeInterval) {
    let file = dl.appendingPathComponent(name)
    try! Data(text.utf8).write(to: file)
    let when = Date(timeIntervalSinceNow: -age)
    try! fm.setAttributes([.creationDate: when, .modificationDate: when], ofItemAtPath: file.path)
}
drop("report (1).bin", "same bytes", age: 50)
drop("report.bin", "same bytes", age: 100)
drop("report (2).bin", "same bytes", age: 20)
drop("lookalike (1).bin", "same size!", age: 30)
drop("empty.bin", "", age: 90)
drop("empty (1).bin", "", age: 80)
drop("fresh (1).bin", "same bytes", age: 0)
drop("half.bin.crdownload", "same bytes", age: 60)
try! fm.createSymbolicLink(at: dl.appendingPathComponent("link.bin"), withDestinationURL: dl.appendingPathComponent("report.bin"))
func freshYard() -> Yard {
    Yard(downloads: dl, documents: dupes.appendingPathComponent("Documents"), appFolders: [], stateFile: dupes.appendingPathComponent("state/state.json"))
}
var sorter = freshYard()
func extras() -> [String] { sorter.scan().proposals.filter { $0.same != nil }.map { "\($0.file.lastPathComponent)=\($0.same!.lastPathComponent)" }.sorted() }
expect(extras(), ["report (1).bin=report.bin", "report (2).bin=report.bin"], "only true copies, and the first one stays")
sorter = freshYard()
expect(extras().count, 2, "the same answer from the saved record")

let copy = sorter.scan().proposals.first { $0.file.lastPathComponent == "report (1).bin" }!
let kept = try! Data(contentsOf: dl.appendingPathComponent("report.bin"))
drop("report.bin", "changed!!!", age: 10)
expect((try? sorter.accept(copy)) == nil, true, "a copy is not trashed once the first file has changed")
expect(fm.fileExists(atPath: copy.file.path), true, "and is still there")
try! fm.removeItem(at: dl.appendingPathComponent("report.bin"))
expect((try? sorter.accept(copy)) == nil, true, "nor once the first file is gone")
expect(extras(), ["report (2).bin=report (1).bin"], "then the next oldest is the one that stays")
let second = sorter.scan().proposals.first { $0.same != nil }!
try! sorter.accept(second)
expect(extras(), [], "no offer for the last copy")
expect(sorter.history.first?.trashed, true, "a trashed copy is recorded")
try! sorter.undo(sorter.history[0])
expect(extras(), ["report (2).bin=report (1).bin"], "undo brings the copy and its offer back")

// A second download of something already filed.
try! fm.createDirectory(at: dupes.appendingPathComponent("Documents"), withIntermediateDirectories: true)
drop("notes.txt", "my notes", age: 40)
let notes = sorter.others(than: []).first { $0.file.lastPathComponent == "notes.txt" }!
try! sorter.keep(notes)
drop("notes.txt", "my notes", age: 30)
let again = sorter.scan().proposals.first { $0.file.lastPathComponent == "notes.txt" }
expect(again?.same?.deletingLastPathComponent().lastPathComponent, "Documents", "a file that was already filed is recognised")
sorter.skip(again!)
expect(sorter.scan().proposals.contains { $0.file.lastPathComponent == "notes.txt" }, false, "a skipped copy is not offered again")

// Two copies of an installer, one from before its app was installed and one from after.
let apps = dupes.appendingPathComponent("Apps")
try! fm.createDirectory(at: apps.appendingPathComponent("Zoom.app"), withIntermediateDirectories: true)
try! fm.setAttributes([.modificationDate: Date(timeIntervalSinceNow: -200)], ofItemAtPath: apps.appendingPathComponent("Zoom.app").path)
drop("Zoom.dmg", "installer", age: 300)
drop("Zoom (1).dmg", "installer", age: 100)
let installers = Yard(downloads: dl, documents: dupes.appendingPathComponent("Documents"), appFolders: [apps], stateFile: dupes.appendingPathComponent("state2/state.json"))
expect(installers.scan().proposals.filter { $0.file.pathExtension == "dmg" }.map(\.file.lastPathComponent), ["Zoom.dmg"], "never both copies of an installer")

// Out of time: no answer rather than a wrong one, and the next scan carries on.
var hurried = SameFiles()
hurried.patience = 0
let pair = ["report (1).bin", "report (2).bin"].map { name -> SameFiles.File in
    let url = dl.appendingPathComponent(name)
    return SameFiles.File(url: url, key: Yard.key(for: url)!, size: 10, arrived: Date())
}
expect(hurried.extras(in: pair).count, 0, "no offer when there was no time to compare")
hurried.patience = 30
expect(hurried.extras(in: pair).count, 1, "found on the next scan")

// Offers made by an older version, without the new fields, still load.
let older = #"{"file":"file:///tmp/a.pdf","key":"k","app":"Zoom"}"#
expect((try? JSONDecoder().decode(Proposal.self, from: Data(older.utf8)))?.app, "Zoom", "older offers still load")

// The line Island shows, and the request it sends back.
func line(_ p: Proposal) -> String { Notch.offer(for: p).map { "\($0.text) [\($0.button)]" } ?? "-" }
let paper = URL(fileURLWithPath: "/d/scan.pdf")
expect(line(Proposal(file: paper, key: "k", name: "Invoice.pdf", folder: URL(fileURLWithPath: "/docs/Receipts and Invoices/2026"))),
       "Invoice → Receipts and Invoices [File it]", "a document's line")
expect(line(Proposal(file: paper, key: "k", name: "Invoice.pdf")), "scan.pdf → Invoice.pdf [Rename]", "a rename's line")
expect(line(Proposal(file: paper, key: "k", same: URL(fileURLWithPath: "/d/old.pdf"))), "scan.pdf is the same as old.pdf [Trash it]", "a copy's line")
expect(line(Proposal(file: paper, key: "k", app: "Zoom")), "-", "installers are not shown at the notch")

let desk = dupes.appendingPathComponent("notch")
var asked: [String] = []
let notch = Notch(folder: desk, queue: .main) { asked.append("\($0.action) \($0.key)"); return Notch.Answer(ok: true, text: "Filed", undo: "/x") }
func ask(_ id: String, _ body: String, age: TimeInterval = 0) {
    let temp = desk.appendingPathComponent("requests/.\(id)")
    try! Data(body.utf8).write(to: temp)
    try! fm.setAttributes([.modificationDate: Date(timeIntervalSinceNow: -age)], ofItemAtPath: temp.path)
    try! fm.moveItem(at: temp, to: desk.appendingPathComponent("requests/\(id).json"))
    RunLoop.main.run(until: Date().addingTimeInterval(0.3))
}
ask("1", #"{"action":"accept","key":"k"}"#)
ask("2", #"{"action":"accept","key":"late"}"#, age: 60)
ask("3", "not json")
expect(asked, ["accept k"], "a fresh request runs once; a late or broken one never does")
expect(fm.fileExists(atPath: desk.appendingPathComponent("answers/1.json").path), true, "the answer is written")
expect(((try? fm.contentsOfDirectory(atPath: desk.appendingPathComponent("requests").path)) ?? ["?"]).count, 0, "requests are cleared")
notch.publish([])
let mode = (try? fm.attributesOfItem(atPath: desk.appendingPathComponent("offers.json").path))?[.posixPermissions] as? Int
expect(mode, 0o600, "only this user can read the offers")
notch.stop()
expect(fm.fileExists(atPath: desk.appendingPathComponent("offers.json").path), false, "offers are withdrawn on quit")

try? fm.removeItem(at: root)
if failures > 0 { print("\(failures) check(s) failed"); exit(1) }
print("✓ file list, trash, undo, extra copy and notch checks pass")
