import Foundation

// Checks the naming rules and installer matching with made-up documents. Run by build.sh.
var failures = 0
func expect<T: Equatable>(_ got: T, _ want: T, _ what: String) {
    if got != want { failures += 1; print("✗ \(what): got \(got), wanted \(want)") }
}
let today = (y: 2026, m: 12, d: 14)

expect(Rules.isVague("Invoice"), true, "Invoice is vague")
expect(Rules.isVague("creditReport_6348568622"), true, "creditReport_123 is vague")
expect(Rules.isVague("CreditReport"), true, "CreditReport is vague")
expect(Rules.isVague("screenshot-2026-12-05-140715"), true, "screenshot is vague")
expect(Rules.isVague("Annual Credit Report - Experian"), false, "a name with the sender is clear")
expect(Rules.isVague("employee hand book"), false, "employee hand book is clear")

let invoice = "ACME TOOLS\nInvoice\nInvoice date: March 3, 2026\nDue date: 04/02/2026\nSold by Amazon Services\nTotal $41.20\nAmazon order 1"
expect(Rules.propose(fileName: "Invoice.pdf", text: invoice, fileDate: today),
       Naming(name: "2026-03-03 Amazon Invoice.pdf", folder: "Receipts and Invoices", year: 2026), "vague invoice")

let report = "Experian\nYour credit report\nDate of birth: 01/02/1990\nReport date 12/14/2026\nExperian credit file"
expect(Rules.propose(fileName: "creditReport_6348568622.pdf", text: report, fileDate: today),
       Naming(name: "2026-12-14 Experian Credit Report.pdf", folder: "Finances", year: 2026), "vague credit report")
expect(Rules.propose(fileName: "Annual Credit Report - Experian.pdf", text: report, fileDate: today),
       Naming(name: "2026-12-14 Annual Credit Report - Experian.pdf", folder: "Finances", year: 2026), "clear name is kept")

expect(Rules.propose(fileName: "employee hand book.pdf", text: "Employee Handbook\nWelcome to the team. This handbook explains", fileDate: today),
       Naming(name: "2026-12-14 employee hand book.pdf", folder: "Manuals", year: 2026), "handbook with no date uses the file date")
expect(Rules.propose(fileName: "scan0004.pdf", text: "Garden Club Spring Newsletter\nHello members, planting starts soon.", fileDate: today),
       Naming(name: "2026-12-14 Garden Club Spring Newsletter.pdf", folder: nil, year: 2026), "unknown kind is renamed in place by its title")
expect(Rules.propose(fileName: "screenshot-2026-12-05-140715.png", text: "", fileDate: today), nil, "nothing readable is left alone")
expect(Rules.propose(fileName: "screenshot-2026-12-05-140715.png", text: "Filter by name\nSome app window text here", fileDate: today), nil, "a screenshot is not named after the words in it")
expect(Rules.propose(fileName: "holiday plans.pdf", text: "Some notes about a trip in 2027", fileDate: today), nil, "clear name, unknown kind is left alone")
expect(Rules.propose(fileName: "2026-03-03 Amazon Invoice.pdf", text: invoice, fileDate: today)?.name, "2026-03-03 Amazon Invoice.pdf", "an already tidy name is not stamped twice")
expect(Rules.date(in: "statement date: 2026-11-30 payment due 12/25/2026", latest: today)?.d, 30, "ISO date")
expect(Rules.date(in: "printed 5 november 2026", latest: today)?.m, 11, "day month year")
expect(Rules.date(in: "copyright 1987", latest: today) == nil, true, "no date")
expect(Rules.date(in: "your next bill is on 01/14/2027. invoice date 12/01/2026", latest: today)?.m, 12, "a date in the future is passed over")
expect(Rules.date(in: "last update 03/04/2026 invoice date: 05/06/2026", latest: today)?.m, 5, "\"update\" is not a date label")
expect(Rules.date(in: "dated \u{0662}\u{0660}\u{0662}\u{0666}-01-02", latest: today) == nil, true, "digits from another script do not crash")
expect(Rules.propose(fileName: "agreement.pdf", text: String(repeating: "This services agreement sets out the terms between the parties. ", count: 12) + "The supplier will send an invoice each month.", fileDate: today), nil, "one late mention of invoice does not make an invoice")
let statement = "Harbor Credit Union\n100 Harbor Street, Suite 4, Springfield\nMember services 555-0100\nAccount statement\nStatement date: 11/30/2026\nPrimary savings and checking summary for the period\nOpening balance 1,200.00  Deposits 800.00  Withdrawals 480.00  Closing balance 1,520.00\nTransactions this period, listed by posting date\n" + String(repeating: "Card purchase AMAZON MKTPLACE 12.00\n", count: 40)
expect(Rules.propose(fileName: "statement.pdf", text: statement, fileDate: today)?.name, "2026-11-30 Statement.pdf", "shops in the transactions are not the sender")

let apps = ["BambuStudio", "PdfCraft", "OBS", "Notes", "Safari", "Blender"]
expect(Installers.installedApp(forInstaller: "Bambu_Studio_mac-v02.09.02.62.dmg", apps: apps), "BambuStudio", "Bambu installer")
expect(Installers.installedApp(forInstaller: "pdfcraft-0.23.2-macos-universal.dmg", apps: apps), "PdfCraft", "PdfCraft installer")
expect(Installers.installedApp(forInstaller: "obs-studio-33.0.3-macos-apple.dmg", apps: apps), "OBS", "OBS installer")
expect(Installers.installedApp(forInstaller: "SomethingElse-1.0.dmg", apps: apps), nil, "unknown installer")
expect(Installers.installedApp(forInstaller: "my notes.pdf", apps: apps), nil, "not an installer")
expect(Installers.installedApp(forInstaller: "jobs-list.dmg", apps: apps), nil, "short app name must start the file name")
expect(Installers.installedApp(forInstaller: "my-blender-addons.pkg", apps: apps), nil, "an app name in the middle is not a match")

if failures > 0 { print("\(failures) check(s) failed"); exit(1) }
print("✓ naming and installer checks pass")
