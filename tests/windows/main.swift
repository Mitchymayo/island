import CoreGraphics
import Foundation

// Checks for the layout maths. Built and run by build.sh; a failure stops the build.
var failures = 0
func expect(_ got: CGRect?, _ want: CGRect, _ name: String) {
    if got != want {
        failures += 1
        print("FAIL \(name): got \(String(describing: got)), want \(want)")
    }
}

// A 1440x875 visible area that starts 25pt up (Dock at the bottom), on a display left of the origin.
let vf = CGRect(x: -1440, y: 25, width: 1440, height: 875)
let win = CGRect(x: -1000, y: 200, width: 600, height: 400)

expect(Layout.frame(for: .leftHalf, visible: vf, window: win), CGRect(x: -1440, y: 25, width: 720, height: 875), "leftHalf")
expect(Layout.frame(for: .rightHalf, visible: vf, window: win), CGRect(x: -720, y: 25, width: 720, height: 875), "rightHalf")
// Odd height: the bottom row gets 437, the top row gets the extra pixel (438).
expect(Layout.frame(for: .topHalf, visible: vf, window: win), CGRect(x: -1440, y: 462, width: 1440, height: 438), "topHalf")
expect(Layout.frame(for: .bottomHalf, visible: vf, window: win), CGRect(x: -1440, y: 25, width: 1440, height: 437), "bottomHalf")
expect(Layout.frame(for: .topLeft, visible: vf, window: win), CGRect(x: -1440, y: 462, width: 720, height: 438), "topLeft")
expect(Layout.frame(for: .topRight, visible: vf, window: win), CGRect(x: -720, y: 462, width: 720, height: 438), "topRight")
expect(Layout.frame(for: .bottomLeft, visible: vf, window: win), CGRect(x: -1440, y: 25, width: 720, height: 437), "bottomLeft")
expect(Layout.frame(for: .bottomRight, visible: vf, window: win), CGRect(x: -720, y: 25, width: 720, height: 437), "bottomRight")
expect(Layout.frame(for: .firstThird, visible: vf, window: win), CGRect(x: -1440, y: 25, width: 480, height: 875), "firstThird")
expect(Layout.frame(for: .centerThird, visible: vf, window: win), CGRect(x: -960, y: 25, width: 480, height: 875), "centerThird")
expect(Layout.frame(for: .lastThird, visible: vf, window: win), CGRect(x: -480, y: 25, width: 480, height: 875), "lastThird")
expect(Layout.frame(for: .firstTwoThirds, visible: vf, window: win), CGRect(x: -1440, y: 25, width: 960, height: 875), "firstTwoThirds")
expect(Layout.frame(for: .lastTwoThirds, visible: vf, window: win), CGRect(x: -960, y: 25, width: 960, height: 875), "lastTwoThirds")
expect(Layout.frame(for: .maximize, visible: vf, window: win), vf, "maximize")
expect(Layout.frame(for: .center, visible: vf, window: win), CGRect(x: -1020, y: 263, width: 600, height: 400), "center")

// A window bigger than the screen is shrunk to fit when centred.
let huge = CGRect(x: 0, y: 0, width: 3000, height: 2000)
expect(Layout.frame(for: .center, visible: vf, window: huge), vf, "center clamps")

// Thirds on a width that does not divide by 3: the zones must tile with no gap or overlap.
let odd = CGRect(x: 0, y: 0, width: 1000, height: 600)
let a = Layout.frame(for: .firstThird, visible: odd, window: win)!
let b = Layout.frame(for: .centerThird, visible: odd, window: win)!
let c = Layout.frame(for: .lastThird, visible: odd, window: win)!
if a.maxX != b.minX || b.maxX != c.minX || c.maxX != odd.maxX {
    failures += 1
    print("FAIL thirds do not tile: \(a) \(b) \(c)")
}

// Not fixed zones.
for action in [Action.restore, .nextDisplay, .prevDisplay] where Layout.frame(for: action, visible: vf, window: win) != nil {
    failures += 1
    print("FAIL \(action) should have no fixed frame")
}

// Moving a left half to a bigger display keeps it a left half.
let small = CGRect(x: 0, y: 0, width: 1000, height: 600)
let big = CGRect(x: 1000, y: -200, width: 2000, height: 1200)
expect(Layout.moved(CGRect(x: 0, y: 0, width: 500, height: 600), from: small, to: big),
       CGRect(x: 1000, y: -200, width: 1000, height: 1200), "moved left half")
// A window hanging off the source screen is pulled fully onto the target.
expect(Layout.moved(CGRect(x: 800, y: 300, width: 500, height: 600), from: small, to: big),
       CGRect(x: 2000, y: -200, width: 1000, height: 1200), "moved clamps")

// Display cycling wraps, and does nothing with one display.
if Layout.displayIndex(from: 0, count: 1, forward: true) != nil { failures += 1; print("FAIL single display") }
if Layout.displayIndex(from: 1, count: 2, forward: true) != 0 { failures += 1; print("FAIL wrap forward") }
if Layout.displayIndex(from: 0, count: 3, forward: false) != 2 { failures += 1; print("FAIL wrap back") }

// Stage Manager strip: 190pt kept clear on the left (or right when the Dock is on the left).
let wide = CGRect(x: 0, y: 0, width: 1512, height: 900)
expect(Layout.reservingStrip(wide, width: 190, onRight: false), CGRect(x: 190, y: 0, width: 1322, height: 900), "strip left")
expect(Layout.reservingStrip(wide, width: 190, onRight: true), CGRect(x: 0, y: 0, width: 1322, height: 900), "strip right")
expect(Layout.reservingStrip(CGRect(x: 0, y: 0, width: 500, height: 900), width: 190, onRight: false),
       CGRect(x: 0, y: 0, width: 500, height: 900), "strip skipped on a narrow screen")
// A left half next to the strip starts after it.
expect(Layout.frame(for: .leftHalf, visible: Layout.reservingStrip(wide, width: 190, onRight: false), window: win),
       CGRect(x: 190, y: 0, width: 661, height: 900), "leftHalf beside strip")

// Drag zones on a 1512x982 screen.
let scr = CGRect(x: 0, y: 0, width: 1512, height: 982)
func zone(_ x: CGFloat, _ y: CGFloat, _ want: Action?, _ name: String) {
    let got = Layout.edgeAction(cursor: CGPoint(x: x, y: y), screen: scr)
    if got != want {
        failures += 1
        print("FAIL zone \(name): got \(String(describing: got)), want \(String(describing: want))")
    }
}
zone(700, 500, nil, "middle")
zone(0, 500, .leftHalf, "left edge")
zone(1511, 500, .rightHalf, "right edge")
zone(700, 981, .maximize, "top edge")
zone(0, 981, .topLeft, "top-left corner")
zone(10, 981, .topLeft, "top edge near left corner")
zone(0, 960, .topLeft, "left edge near top corner")
zone(1511, 981, .topRight, "top-right corner")
zone(0, 0, .bottomLeft, "bottom-left corner")
zone(1511, 10, .bottomRight, "right edge near bottom corner")
zone(300, 0, .firstThird, "bottom edge, left")
zone(756, 0, .centerThird, "bottom edge, middle")
zone(1200, 0, .lastThird, "bottom edge, right")
zone(20, 500, nil, "just inside the left edge")

// Zones for a group: the right number, filling the screen with no overlap.
for count in 1...4 {
    let zones = Layout.zones(for: count).map { Layout.frame(for: $0, visible: vf, window: win)! }
    let area = zones.reduce(0) { $0 + $1.width * $1.height }
    let overlap = zones.indices.contains { i in zones.indices.contains { $0 > i && !zones[i].intersection(zones[$0]).isEmpty } }
    if zones.count != count || area != vf.width * vf.height || overlap { failures += 1; print("FAIL zones for \(count)") }
}

// Windows that refuse to get small, on a laptop screen beside the Stage Manager strip (1322 wide).
let lap = CGRect(x: 190, y: 0, width: 1322, height: 900)
func fitted(_ needs: [CGSize]) -> [CGRect] { Layout.fitted(needs: needs, visible: lap) }
func check(_ ok: Bool, _ name: String) { if !ok { failures += 1; print("FAIL \(name)") } }
func need(_ w: CGFloat, _ h: CGFloat = 0) -> CGSize { CGSize(width: w, height: h) }
for count in 1...4 {
    check(fitted(Array(repeating: .zero, count: count)) == Layout.zones(for: count).map { Layout.frame(for: $0, visible: lap, window: win)! },
          "fitted without limits is the normal layout, \(count)")
}
check(fitted([need(900), .zero]) == [CGRect(x: 190, y: 0, width: 900, height: 900), CGRect(x: 1090, y: 0, width: 422, height: 900)], "wide left")
check(fitted([.zero, need(900)]) == [CGRect(x: 190, y: 0, width: 422, height: 900), CGRect(x: 612, y: 0, width: 900, height: 900)], "wide right")
check(fitted([need(900), need(800)]) == [CGRect(x: 190, y: 0, width: 900, height: 900), CGRect(x: 712, y: 0, width: 800, height: 900)], "both wide: overlap, on screen")
check(fitted([.zero, need(800), .zero]).map(\.width) == [522, 800, 800], "three, one wide quarter")
check(fitted([.zero, .zero, need(0, 600), .zero]).map(\.height) == [300, 450, 600, 450], "four, one tall quarter")
check(fitted([need(5000, 5000), .zero]).allSatisfy { lap.contains($0) }, "bigger than the screen")

// Neighbours touch when a window came out smaller than asked. A terminal takes 657 of its 661 points.
let room = CGRect(x: 190, y: 30, width: 1322, height: 872)
let pair = Layout.fitted(needs: [.zero, .zero], visible: room)
var snug = Layout.snug(targets: pair, sizes: [CGSize(width: 657, height: 872), pair[1].size], visible: room)
expect(snug[0], CGRect(x: 190, y: 30, width: 657, height: 872), "snug: the terminal keeps its width")
expect(snug[1], CGRect(x: 847, y: 30, width: 665, height: 872), "snug: its neighbour starts where it ends")
snug = Layout.snug(targets: pair, sizes: pair.map(\.size), visible: room)
expect(snug[0], pair[0], "snug: exact windows stay (left)")
expect(snug[1], pair[1], "snug: exact windows stay (right)")
let four = Layout.fitted(needs: Array(repeating: .zero, count: 4), visible: room)
snug = Layout.snug(targets: four, sizes: [CGSize(width: 657, height: 430)] + four.dropFirst().map(\.size), visible: room)
expect(snug[2], CGRect(x: 190, y: 30, width: 661, height: 442), "snug: the lower window reaches the upper one")
let tight = Layout.fitted(needs: [CGSize(width: 800, height: 0), CGSize(width: 700, height: 0)], visible: room)
snug = Layout.snug(targets: tight, sizes: tight.map(\.size), visible: room)
expect(snug[1], tight[1], "snug: windows with no room for both stay on their own edge")

// Dragging a snapped window away: the old size, with the pointer still on the title bar.
let half = CGRect(x: 190, y: 30, width: 661, height: 872), old = CGSize(width: 400, height: 300)
let moved = Layout.unsnapped(half, to: old, grabbed: CGPoint(x: 520.5, y: 890), cursor: CGPoint(x: 700, y: 600))
expect(moved, CGRect(x: 500, y: 312, width: 400, height: 300), "unsnapped: held in the middle, 12 points below the top")
let rightGrab = Layout.unsnapped(half, to: old, grabbed: CGPoint(x: 840, y: 890), cursor: CGPoint(x: 840, y: 890))
check(rightGrab.minX < 840 && rightGrab.maxX > 840 && rightGrab.maxY == half.maxY, "unsnapped: held near the right end")

// Grouping similar apps.
func open(_ app: String, _ id: String, _ category: String = "") -> WindowInfo {
    WindowInfo(app: app, bundleID: id, category: category)
}
func groups(_ windows: [WindowInfo], _ want: [Suggestion], _ name: String) {
    let got = Similar.suggestions(for: windows)
    if got != want { failures += 1; print("FAIL groups \(name): got \(got), want \(want)") }
}
let term = open("Terminal", "com.apple.Terminal"), brave = open("Brave Browser", "com.brave.Browser")
let discord = open("Discord", "com.hnc.Discord"), messages = open("Messages", "com.apple.MobileSMS")
let preview = open("Preview", "com.apple.Preview"), finder = open("Finder", "com.apple.finder")
groups([term, brave, discord, term, messages],
       [Suggestion(name: "Code", members: [0, 3]), Suggestion(name: "Chat", members: [2, 4])], "a browser stays out of Code")
groups([preview, finder, preview], [Suggestion(name: "Preview", members: [0, 2])], "one app")
groups([open("Figure", "x.figure", "public.app-category.graphics-design"), open("Pixels", "x.pixels", "public.app-category.photography")],
       [Suggestion(name: "Design", members: [0, 1])], "the app's own category")
groups(Array(repeating: term, count: 6), [Suggestion(name: "Code", members: [0, 1, 2, 3]),
       Suggestion(name: "Terminal", members: [4, 5])], "at most four windows")
groups([term, discord], [], "nothing alike")
groups([], [], "no windows")

if failures > 0 {
    print("✗ \(failures) check(s) failed")
    exit(1)
}
print("✓ layout and grouping checks passed")
