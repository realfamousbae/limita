import Foundation

/// When the dashboard and the pill wear their winter look: 1 December to 14 January, both
/// included, in local time. Outside it there is neither snow nor its button.
enum HolidaySeason {
    static func contains(_ date: Date, calendar: Calendar = localGregorian) -> Bool {
        let day = calendar.dateComponents([.month, .day], from: date)
        return day.month == 12 || (day.month == 1 && (day.day ?? 0) <= 14)
    }

    /// The Mac may be set to another calendar, whose months are not these.
    static var localGregorian: Calendar {
        var calendar = Calendar(identifier: .gregorian)
        calendar.timeZone = .current
        return calendar
    }
}
