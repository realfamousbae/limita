import SwiftUI

/// The falling snow and the snow lying on edges, as pure geometry. `windows/app/src/snow.ts`
/// has the same formulas and numbers; change them together.
///
/// A flake's place depends only on its index and the time, so redrawing the dashboard
/// never disturbs the snowfall.
enum Snow {
    struct Flake: Equatable {
        var x: Double
        var y: Double
        var radius: Double
        var opacity: Double
    }

    static let fps: Double = 30
    /// The site's three depths, dimmer here: the numbers are drawn over them.
    private static let layers: [(upTo: Double, radius: Double, speed: Double, opacity: Double, drift: Double)] = [
        (0.53, 1.15, 14, 0.18, 5),
        (0.85, 1.9, 24, 0.26, 8),
        (1, 2.9, 36, 0.34, 12),
    ]

    static func flakeCount(width: Double, height: Double) -> Int {
        Int(max(24, min(70, (width * height / 8000).rounded())))
    }

    static func flakes(width: Double, height: Double, time: Double) -> [Flake] {
        guard width > 0, height > 0 else { return [] }
        let count = flakeCount(width: width, height: height)
        return (0..<count).map { index in
            let depth = (Double(index) + 0.5) / Double(count)
            let layer = layers.first { depth <= $0.upTo } ?? layers[2]
            let variation = 0.72 + 0.56 * noise(index, 1)
            let radius = layer.radius * variation
            let sway = layer.drift * sin(0.9 * time + 2 * .pi * noise(index, 2))
            let x = noise(index, 3) * width + 0.4 * layer.drift * time + sway
            let y = noise(index, 4) * height + layer.speed * variation * time
            return Flake(
                x: wrap(x, width + 2 * radius) - radius,
                y: wrap(y, height + 2 * radius) - radius,
                radius: radius,
                opacity: layer.opacity * (0.78 + 0.22 * noise(index, 5))
            )
        }
    }

    /// How deep the snow lies `x` from the left end of an edge: uneven, thinning out to
    /// nothing at both ends. At most 4.4.
    static func depth(at x: Double, width: Double) -> Double {
        let edge = max(0, min(1, min(x, width - x) / 28))
        let taper = edge * edge * (3 - 2 * edge)
        return taper * (2.6 + 1.1 * sin(x / 19 + 0.6) + 0.7 * sin(x / 7.7 + 2.1))
    }

    /// A fixed number in 0..<1 for a flake's property.
    private static func noise(_ index: Int, _ property: Int) -> Double {
        let value = sin(Double(index) * 12.9898 + Double(property) * 78.233) * 43758.5453
        return value - value.rounded(.down)
    }

    private static func wrap(_ value: Double, _ length: Double) -> Double {
        value - length * (value / length).rounded(.down)
    }
}

/// Snow falling behind the dashboard's numbers. Still when the user asked for less motion.
struct Snowfall: View {
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    var body: some View {
        TimelineView(.animation(minimumInterval: 1 / Snow.fps, paused: reduceMotion)) { context in
            // Any fixed moment will do for the still picture.
            let time = reduceMotion ? 0 : context.date.timeIntervalSinceReferenceDate
            Canvas { canvas, size in
                for flake in Snow.flakes(width: size.width, height: size.height, time: time) {
                    let radius = flake.radius * 1.3
                    let center = CGPoint(x: flake.x, y: flake.y)
                    let box = CGRect(x: center.x - radius, y: center.y - radius, width: 2 * radius, height: 2 * radius)
                    canvas.fill(Path(ellipseIn: box), with: .radialGradient(
                        Gradient(stops: [
                            .init(color: .white.opacity(flake.opacity), location: 0),
                            .init(color: .white.opacity(flake.opacity), location: 0.35),
                            .init(color: .white.opacity(0), location: 1),
                        ]),
                        center: center, startRadius: 0, endRadius: radius
                    ))
                }
            }
        }
        .allowsHitTesting(false)
        .accessibilityHidden(true)
    }
}

/// Snow lying along the bottom of its frame.
struct SnowDrift: Shape {
    static let height: CGFloat = 5

    /// Kept clear above the dashboard all season, so switching the snow does not move it.
    static func room(inSeason: Bool) -> CGFloat { inSeason ? height : 0 }

    func path(in rect: CGRect) -> Path {
        var path = Path()
        path.move(to: CGPoint(x: rect.minX, y: rect.maxY))
        for x in stride(from: 0, through: rect.width, by: 1) {
            path.addLine(to: CGPoint(x: rect.minX + x, y: rect.maxY - Snow.depth(at: x, width: rect.width)))
        }
        path.addLine(to: CGPoint(x: rect.maxX, y: rect.maxY))
        path.closeSubpath()
        return path
    }
}

/// Snow on top of the pill: it follows the capsule's round ends from the inside, so the
/// pill keeps its size and outline.
struct PillSnowCap: Shape {
    func path(in rect: CGRect) -> Path {
        let radius = rect.height / 2
        func top(_ x: CGFloat) -> CGFloat {
            let fromCenter = max(0, radius - min(x, rect.width - x))
            return rect.minY + radius - max(0, radius * radius - fromCenter * fromCenter).squareRoot()
        }
        let steps = Array(stride(from: 0, through: rect.width, by: 1))
        var path = Path()
        path.move(to: CGPoint(x: rect.minX, y: top(0)))
        for x in steps { path.addLine(to: CGPoint(x: rect.minX + x, y: top(x))) }
        for x in steps.reversed() {
            path.addLine(to: CGPoint(x: rect.minX + x, y: top(x) + 0.9 * Snow.depth(at: x, width: rect.width)))
        }
        path.closeSubpath()
        return path
    }
}

extension View {
    /// Lying snow: bright, a touch cooler and dimmer than the white text.
    func snowColored() -> some View {
        foregroundStyle(Color(red: 0.90, green: 0.94, blue: 0.98).opacity(0.88))
            .allowsHitTesting(false)
            .accessibilityHidden(true)
    }
}

/// The winter-look toggle: a snowflake, crossed out while the look is off.
struct HolidayGlyph: View {
    let crossedOut: Bool

    var body: some View {
        ZStack {
            Image(systemName: "snowflake")
                .font(.system(size: 11, weight: .bold))
            if crossedOut { GlyphSlash() }
        }
    }
}
