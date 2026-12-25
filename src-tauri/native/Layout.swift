import CoreGraphics

/// Every window action Island can perform.
enum Action: String, CaseIterable {
    case leftHalf, rightHalf, topHalf, bottomHalf
    case topLeft, topRight, bottomLeft, bottomRight
    case firstThird, centerThird, lastThird
    case firstTwoThirds, lastTwoThirds
    case maximize, center, restore
    case nextDisplay, prevDisplay
}

/// Pure geometry. All rects use AppKit coordinates (origin bottom-left, y grows up),
/// so "top" means the larger y values.
enum Layout {
    /// Target frame for a snap action inside a screen's visible area.
    /// Returns nil for actions that are not a fixed zone (restore, display moves).
    static func frame(for action: Action, visible vf: CGRect, window: CGRect) -> CGRect? {
        let halfW = (vf.width / 2).rounded(.down)
        let halfH = (vf.height / 2).rounded(.down)
        let thirdW = (vf.width / 3).rounded(.down)
        let restW = vf.width - halfW      // right column takes the odd pixel
        let restH = vf.height - halfH     // top row takes the odd pixel
        let topY = vf.minY + halfH
        let rightX = vf.minX + halfW

        switch action {
        case .leftHalf: return CGRect(x: vf.minX, y: vf.minY, width: halfW, height: vf.height)
        case .rightHalf: return CGRect(x: rightX, y: vf.minY, width: restW, height: vf.height)
        case .topHalf: return CGRect(x: vf.minX, y: topY, width: vf.width, height: restH)
        case .bottomHalf: return CGRect(x: vf.minX, y: vf.minY, width: vf.width, height: halfH)
        case .topLeft: return CGRect(x: vf.minX, y: topY, width: halfW, height: restH)
        case .topRight: return CGRect(x: rightX, y: topY, width: restW, height: restH)
        case .bottomLeft: return CGRect(x: vf.minX, y: vf.minY, width: halfW, height: halfH)
        case .bottomRight: return CGRect(x: rightX, y: vf.minY, width: restW, height: halfH)
        case .firstThird: return CGRect(x: vf.minX, y: vf.minY, width: thirdW, height: vf.height)
        case .centerThird: return CGRect(x: vf.minX + thirdW, y: vf.minY, width: thirdW, height: vf.height)
        case .lastThird:
            return CGRect(x: vf.minX + 2 * thirdW, y: vf.minY, width: vf.width - 2 * thirdW, height: vf.height)
        case .firstTwoThirds: return CGRect(x: vf.minX, y: vf.minY, width: 2 * thirdW, height: vf.height)
        case .lastTwoThirds:
            return CGRect(x: vf.minX + thirdW, y: vf.minY, width: vf.width - thirdW, height: vf.height)
        case .maximize: return vf
        case .center:
            let w = min(window.width, vf.width), h = min(window.height, vf.height)
            return CGRect(x: (vf.midX - w / 2).rounded(), y: (vf.midY - h / 2).rounded(), width: w, height: h)
        case .restore, .nextDisplay, .prevDisplay: return nil
        }
    }

    /// Zones for a group of windows, the main one first. Three windows get a half and two quarters,
    /// because thirds are narrower than many apps allow.
    static func zones(for count: Int) -> [Action] {
        switch count {
        case ..<1: return []
        case 1: return [.maximize]
        case 2: return [.leftHalf, .rightHalf]
        case 3: return [.leftHalf, .topRight, .bottomRight]
        default: return [.topLeft, .topRight, .bottomLeft, .bottomRight]
        }
    }

    /// Frames for a group when some windows refuse to get as small as their zone. `needs` holds the
    /// smallest size each window is known to accept, or zero. A window that needs more room gets
    /// it and its neighbours shrink. When there is not enough room for all, windows stay against
    /// their own screen edge and overlap in the middle, never off screen.
    static func fitted(needs: [CGSize], visible vf: CGRect) -> [CGRect] {
        let zones = zones(for: needs.count)
        guard zones.count == needs.count, needs.count > 1 else { return Array(repeating: vf, count: zones.count) }

        /// Size of the first of two neighbours sharing `total`. `half` is the even split.
        func share(_ total: CGFloat, half: CGFloat, first: CGFloat, second: CGFloat) -> CGFloat {
            if first > half { return min(first, total) }
            if second > total - half { return max(total - second, first) }
            return half
        }
        func isLeft(_ zone: Action) -> Bool { [.leftHalf, .topLeft, .bottomLeft].contains(zone) }
        func need(left: Bool) -> CGFloat {
            zip(zones, needs).filter { isLeft($0.0) == left }.map(\.1.width).max() ?? 0
        }
        let leftWidth = share(vf.width, half: (vf.width / 2).rounded(.down), first: need(left: true), second: need(left: false))

        return zones.indices.map { i in
            let left = isLeft(zones[i])
            let width = min(max(left ? leftWidth : vf.width - leftWidth, needs[i].width), vf.width)
            var height = vf.height, top = true
            // A quarter shares its column with the other quarter on the same side.
            if let j = zones.indices.first(where: { $0 != i && isLeft(zones[$0]) == left }) {
                top = i < j
                let bottom = share(vf.height, half: (vf.height / 2).rounded(.down),
                                   first: needs[max(i, j)].height, second: needs[min(i, j)].height)
                height = min(max(top ? vf.height - bottom : bottom, needs[i].height), vf.height)
            }
            return CGRect(x: left ? vf.minX : vf.maxX - width, y: top ? vf.maxY - height : vf.minY,
                          width: width, height: height)
        }
    }

    /// Closes the gaps left by windows that came out smaller than asked, such as terminals, which
    /// only take whole characters. `targets` are the frames asked for and `sizes` what each window
    /// took. The right column starts where the left one ends and the lower window where the upper
    /// one ends, so neighbours touch and any spare points end up at the screen edge.
    static func snug(targets: [CGRect], sizes: [CGSize], visible vf: CGRect) -> [CGRect] {
        let zones = zones(for: targets.count)
        guard zones.count == targets.count, sizes.count == targets.count, targets.count > 1 else { return targets }
        func isLeft(_ i: Int) -> Bool { [.leftHalf, .topLeft, .bottomLeft].contains(zones[i]) }
        // Real overlaps (no room for everyone) are left as they are.
        let left = zones.indices.filter(isLeft), right = zones.indices.filter { !isLeft($0) }
        let edge = left.map { targets[$0].minX + min(targets[$0].width, sizes[$0].width) }.max() ?? vf.midX
        let overlaps = left.contains { l in right.contains { targets[l].maxX > targets[$0].minX + 0.5 } }
        var out = targets
        if !overlaps {
            for i in left { out[i].size.width = edge - out[i].minX }
            for i in right { out[i] = CGRect(x: edge, y: out[i].minY, width: vf.maxX - edge, height: out[i].height) }
        }
        for column in [left, right] where column.count == 2 {
            let (top, bottom) = (column[0], column[1])
            guard targets[top].minY >= targets[bottom].maxY - 0.5 else { continue }
            let line = targets[top].maxY - min(targets[top].height, sizes[top].height)
            out[top] = CGRect(x: out[top].minX, y: line, width: out[top].width, height: targets[top].maxY - line)
            out[bottom].size.height = line - out[bottom].minY
        }
        return out
    }

    /// Moves a window from one screen's visible area to another, keeping the same
    /// relative position and size (a left half stays a left half).
    static func moved(_ window: CGRect, from a: CGRect, to b: CGRect) -> CGRect {
        guard a.width > 0, a.height > 0 else { return b }
        let w = min((window.width / a.width * b.width).rounded(), b.width)
        let h = min((window.height / a.height * b.height).rounded(), b.height)
        var x = (b.minX + (window.minX - a.minX) / a.width * b.width).rounded()
        var y = (b.minY + (window.minY - a.minY) / a.height * b.height).rounded()
        x = max(b.minX, min(x, b.maxX - w))
        y = max(b.minY, min(y, b.maxY - h))
        return CGRect(x: x, y: y, width: w, height: h)
    }

    /// A snapped window being dragged away, at its old size. `window` is where it was when it was
    /// `grabbed`. The pointer keeps its distance to the top edge and its place along the title bar,
    /// so the window does not slip out from under it. Worked out from the grab, because the place
    /// an app reports during a drag runs behind the pointer.
    static func unsnapped(_ window: CGRect, to size: CGSize, grabbed: CGPoint, cursor: CGPoint) -> CGRect {
        let along = window.width > 0 ? min(max((grabbed.x - window.minX) / window.width, 0), 1) : 0.5
        let top = cursor.y + (window.maxY - grabbed.y)
        return CGRect(x: (cursor.x - along * size.width).rounded(), y: (top - size.height).rounded(),
                      width: size.width, height: size.height)
    }

    /// Shrinks a visible area so a strip of `width` along one side stays uncovered
    /// (Stage Manager's recent apps). Left alone if the screen is too narrow for it.
    static func reservingStrip(_ vf: CGRect, width: CGFloat, onRight: Bool) -> CGRect {
        guard width > 0, vf.width > width * 3 else { return vf }
        return CGRect(x: onRight ? vf.minX : vf.minX + width, y: vf.minY,
                      width: vf.width - width, height: vf.height)
    }

    /// The snap a cursor position asks for while dragging a window, or nil away from the edges.
    /// `screen` is the full screen frame. Corners give quarters, the top edge maximizes,
    /// the sides give halves and the bottom edge gives thirds.
    static func edgeAction(cursor p: CGPoint, screen s: CGRect, margin: CGFloat = 6, corner: CGFloat = 28) -> Action? {
        let left = p.x <= s.minX + margin, right = p.x >= s.maxX - margin
        let top = p.y >= s.maxY - margin, bottom = p.y <= s.minY + margin
        guard left || right || top || bottom else { return nil }

        let nearLeft = p.x <= s.minX + corner, nearRight = p.x >= s.maxX - corner
        let nearTop = p.y >= s.maxY - corner, nearBottom = p.y <= s.minY + corner
        if (left && nearTop) || (top && nearLeft) { return .topLeft }
        if (right && nearTop) || (top && nearRight) { return .topRight }
        if (left && nearBottom) || (bottom && nearLeft) { return .bottomLeft }
        if (right && nearBottom) || (bottom && nearRight) { return .bottomRight }

        if top { return .maximize }
        if left { return .leftHalf }
        if right { return .rightHalf }
        let third = s.width / 3
        if p.x < s.minX + third { return .firstThird }
        if p.x < s.minX + 2 * third { return .centerThird }
        return .lastThird
    }

    /// Index of the display to move to, wrapping around. Nil when there is only one.
    static func displayIndex(from current: Int, count: Int, forward: Bool) -> Int? {
        guard count > 1 else { return nil }
        return (current + (forward ? 1 : count - 1)) % count
    }
}
