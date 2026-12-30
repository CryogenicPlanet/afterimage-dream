import Foundation

extension Effects {
  var transport: String {
    (carsAvailable ? "Taxis at the rear exit." : "Taxi desk: NO CARS LEFT.")
      + (heated ? " Heaters working." : " No heating.")
      + (cancelled == true ? " The train is cancelled." : "")
  }
  var carsAvailable: Bool { cars != false }
  var heated: Bool { heat != false && powered }
  var chilly: Bool { snow > 0.05 || !heated }
  var disrupted: Bool { cancelled == true || held == true || delay >= 60 }
}
extension station_Dream {
  var walking: Bool { position != destination || depth != targetZ }
  var z: Double { action == 12 ? -Double(max(0, position - 970)) / 38 : Double(depth) / 60 }
  var seated: Bool { action == 16 && !walking }
}

enum Intention: String {
  case wait = "waiting for the train"
  case timetable = "checking departures"
  case warm = "resting on the sheltered bench"
  case taxi = "checking the taxi rank"
  case collect = "checking left luggage before leaving"
  case leave = "walking to the taxi exit"
  case stranded = "waiting for a car to become available"
  case protect = "protecting the statement"
}

// The model can choose a goal. The simulation follows through between turns,
// including interruptions and arrival deadlines, without inference per frame.
struct Routine {
  var goal = Intention.wait
  var stay = 0, reconsiderAt = 0
  var trip = false, warned = false, wasDisrupted = false, wasCold = false
  var lastCars = true
}
extension Platform {
  func plan(_ goal: Intention, _ action: Int32) {
    if routine.goal == goal && dream.action == action { return }
    routine.goal = goal
    routine.stay = 0
    step(action)
    log(who + " · plan", goal.rawValue)
  }
  func intent(_ action: String) -> String? {
    switch action {
    case "taxi":
      routine.trip = true
      routine.warned = false
      plan(rules.fx.carsAvailable ? .taxi : .stranded, rules.fx.carsAvailable ? 17 : 16)
    case "reconsider":
      routine.warned = true
      routine.trip = true
      plan(.stranded, 16)
    case "sit": plan(.warm, 16)
    case "check": plan(routine.trip ? .collect : .protect, 10)
    case "watch", "wait", "hide", "board":
      routine.goal = .wait
      routine.stay = 0
      routine.reconsiderAt = Int(dream.ticks) + 240
      step(["watch": 14, "wait": 13, "hide": 11, "board": 12][action]!)
    default: return nil
    }
    return "You are " + routine.goal.rawValue + "."
  }
  func think() {
    guard dream.outcome == 0 else { return }
    let fx = rules.fx
    let newTrip = fx.disrupted && !routine.wasDisrupted
    let newlyCold = fx.chilly && !routine.wasCold
    if !routine.lastCars && fx.carsAvailable { routine.warned = false }
    if routine.wasDisrupted && !fx.disrupted && routine.trip {
      routine.trip = false
      routine.warned = false
      if routine.goal != .protect && routine.goal != .collect {
        plan(.timetable, 14)
      } else {
        routine.goal = .protect
      }
    }
    routine.lastCars = fx.carsAvailable
    routine.wasDisrupted = fx.disrupted
    routine.wasCold = fx.chilly
    if newTrip { routine.trip = true }
    if routine.goal == .protect && (dream.walking || routine.stay < 450) {
      if !dream.walking { routine.stay += 1 }
      return
    }
    if routine.trip && (!fx.carsAvailable || routine.warned) {
      if routine.goal != .stranded { plan(.stranded, 16) }
      return
    }
    if dream.action == 12 && dream.departure >= 0 { return }
    if routine.trip && (newTrip || routine.goal == .stranded || routine.goal == .protect) {
      plan(.taxi, 17)
    } else if !routine.trip && newlyCold && routine.goal != .warm {
      plan(.warm, 16)
    }
    if dream.walking || talking || pending != nil || Int(dream.ticks) < routine.reconsiderAt {
      return
    }
    routine.stay += 1
    switch routine.goal {
    case .taxi:
      if routine.stay >= 450 {
        if story == 0 && personalSuspicion < 65 {
          plan(.collect, 10)
        } else {
          routine.warned = true
          plan(.stranded, 16)
        }
      }
    case .collect:
      if routine.stay >= 750 && dream.access != 0 { plan(.leave, 18) }
    case .leave:
      if routine.stay >= 90 { step(20) }
    case .protect: if routine.stay >= 750 { plan(.timetable, 14) }
    case .stranded: break
    default:
      if routine.trip && routine.stay >= 240 {
        plan(.taxi, 17)
      } else if routine.stay >= 540 {
        if routine.goal == .timetable {
          plan(fx.chilly ? .warm : .wait, fx.chilly ? 16 : 19)
        } else {
          plan(.timetable, 14)
        }
      }
    }
  }
}
