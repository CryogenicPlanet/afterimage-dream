import SceneKit

extension Game {
  var now: Double { Double(r.ticks) / 30 }
  var situationTitle: String {
    if hall.ignition.burning { return "Evacuating" }
    return director.status
  }

  // Player directions out-rank the programme. A spectator can leave alone.
  // If a principal leaves, the other actors have to wait for them.
  func releasePart(_ i: Int, until: Double) {
    people[i].directedUntil = until
    guard let run = director.current, let mark = run.marks[i] else { return }
    if mark.required {
      hold(run, names[i] + " stepped away.")
    } else {
      run.marks.removeValue(forKey: i)
    }
  }

  func direct(_ op: Change.Direction) -> String? {
    let old = director.current?.cue.id == op.id
    let index = director.pending.firstIndex { $0.id == op.id }
    guard let event = Catalogue.book.events[op.id], old || index != nil || op.op == .stage else { return nil }
    var cue = old ? director.current!.cue :
      index.map { director.pending[$0] } ?? Programme.Cue(at: now, id: op.id)
    if op.op == .postpone && max(now, cue.at) + op.seconds! >= Double(r.deadline) / 30 { return nil }
    if old || op.op == .stage { closePerformance("Called off") }
    if !old, let index { director.pending.remove(at: index) }
    if op.op == .cancel { return event.title + " cancelled." }
    if op.op == .stage {
      cue.at = now
      cue.place = op.place ?? cue.place
      for part in event.parts { people[roleIDs[part.role]!].directedUntil = 0 }
      director.current = Performance(cue)
      runSchedule(0)
      return event.title + " called in the " + cue.location + "."
    }
    cue.at = max(now, cue.at) + op.seconds!
    director.pending.append(cue)
    director.pending.sort { $0.at < $1.at }
    return event.title + " delayed by \(Int(op.seconds!))s."
  }

  private func relinquish(_ run: Performance) {
    for i in run.marks.keys {
      let a = people[i]
      guard pursuit.hunters[i] == nil, a.escape == nil else { continue }
      a.epoch += 1
      a.dancing = false
      a.route = []
      a.activity = "Mingling"
      a.next = elapsed + 0.6 + Double(i * 17 % 29) * 0.24
    }
    run.marks.removeAll()
    director.flashUntil = -1
  }
  func closePerformance(_ reason: String) {
    guard let run = director.current else { return }
    record("Reception", run.event.title + " · " + reason)
    relinquish(run)
    director.current = nil
    latest = "The gathering has dispersed."
  }
  func hold(_ run: Performance, _ reason: String) {
    if run.state != .waiting || reason != run.reason {
      record("Reception", run.event.title + " on hold. " + reason)
      relinquish(run)
      run.state = .waiting
      run.reason = reason
      run.opportunityStarted = false
      run.sight = 0
      latest = director.summary
    }
    run.retry = now + 0.65
  }

  // The navmesh routes to half-metre cells. Add the final sub-cell step
  // separately and refuse a formation if a lead can't reach the precise mark.
  func approach(_ start: Point, _ end: Point) -> [Point]? {
    guard routes.clear(end) else { return nil }
    if routes.visible(start, end) { return distance(start, end) < 0.001 ? [] : [end] }
    var path = routes.path(start, end)
    guard let last = path.first, routes.visible(last, end) else { return nil }
    if distance(last, end) > 0.001 { path.insert(end, at: 0) }
    return path
  }

  private func assign(_ i: Int, _ mark: Mark, _ run: Performance, _ route: [Point]) {
    run.marks[i] = mark
    let a = people[i]
    a.route = route
    a.epoch += 1
    a.escape = nil
    a.follow = nil
    a.dancing = false
    a.activity = run.event.call
  }

  private func canDance(_ center: Point) -> Bool {
    if distance(p, center) < 1.64 || !routes.clear(center) { return false }
    for k in 0..<18 {
      let angle = Double(k) * .pi / 9
      let axis = Point(cos(angle), sin(angle))
      if !routes.clear(center + axis * 0.55) || !routes.clear(center + axis * 1.05) { return false }
    }
    return true
  }

  private func assemble(_ run: Performance) {
    let event = run.event
    let cast = event.parts.map { roleIDs[$0.role]! }
    guard !cast.contains(where: { people[$0].directedUntil > elapsed }) else {
      hold(run, "A performer is away.")
      return
    }
    let anchor = places[run.cue.location]!
    let offsets: [Point] = [.zero, [0,-2.2], [0,2.2], [-2.3,0], [2.3,0], [-1.65,-1.6], [1.65,1.6]]
    for offset in offsets {
      let center = anchor + offset
      if !run.dancers.isEmpty && !canDance(center) { continue }
      let marks = event.parts.map { Mark(point: center + $0.offset, action: $0.action, required: true) }
      if !zip(cast,marks).allSatisfy({ i, mark in distance(p, mark.point) > people[i].clearance + 0.06 }) { continue }
      let paths = zip(cast,marks).compactMap { i, mark in approach(people[i].pos, mark.point) }
      guard paths.count == cast.count else { continue }
      if let camera = marks.first(where: { $0.action == .camera }),
        !marks.allSatisfy({ routes.visible(camera.point, $0.point) }) { continue }
      run.center = center
      for j in cast.indices { assign(cast[j], marks[j], run, paths[j]) }
      seatGuests(run)
      run.state = .assembling
      run.checkAt = now + 1
      record("Reception", "\(event.call) · \(run.cue.location) · \(run.marks.count) places")
      return
    }
    hold(run, "The floor is blocked.")
  }

  private func seatGuests(_ run: Performance) {
    // Fill the closest row first. Send nearby spectators to nearby marks to
    // minimize crossing through the centre and preserve an open entry lane.
    let seats = run.event.positions().map { (run.center + $0.0, $0.1) }
    var available = people.indices.filter {
      !director.owns($0) && people[$0].directedUntil <= elapsed && channel != $0
        && ($0 >= 8 || distance(people[$0].pos, run.center) < 5)
    }
    var seated = 0
    for (q, action) in seats {
      guard seated < run.event.guests, !available.isEmpty else { break }
      if distance(q,p) < 1.0 || !routes.clear(q)
        || run.marks.values.contains(where: { distance(q,$0.point) < 0.7 }) { continue }
      if run.event.audience != .queue && !routes.visible(q,run.center) { continue }
      let i = available.min { distance(people[$0].pos,q) < distance(people[$1].pos,q) }!
      guard let path = approach(people[i].pos,q) else { continue }
      assign(i, Mark(point:q, action:action, required:false),run,path)
      available.removeAll { $0 == i }
      seated += 1
    }
  }

  func runSchedule(_ dt: Double) {
    if let run = director.current {
      let next = director.pending.first
      let expires = min(run.cue.at + run.event.seconds + 18, next?.at ?? .infinity)
      if run.clock >= run.event.seconds || now >= expires ||
        (run.state != .live && now >= (next?.callAt ?? .infinity) && now >= run.cue.at + 20) {
        closePerformance(run.state == .live ? "Finished" : "Missed the window")
      }
    }
    if director.current == nil, let cue = director.pending.first, now >= cue.callAt {
      director.pending.removeFirst()
      director.current = Performance(cue)
    }
    guard let run = director.current else { return }
    if hall.ignition.burning { hold(run, "Guests are evacuating."); return }
    if !pursuit.hunters.isEmpty { hold(run, "The crowd has turned."); return }
    if mood.dark && run.event.needsLight == true { hold(run, "The lights are out."); return }
    if run.state == .waiting {
      guard now >= run.retry else { return }
      assemble(run)
      if run.state == .waiting { return }
    }
    if now >= run.checkAt {
      run.checkAt = now + 0.7
      if !run.dancers.isEmpty && !canDance(run.center) {
        hold(run, "Making room for the couple.")
        return
      }
      for (i, mark) in run.marks {
        let guest = people[i]
        if !routes.clear(mark.point) {
          if mark.required { hold(run, "A mark is obstructed."); return }
          run.marks.removeValue(forKey:i)
        } else if guest.route.isEmpty && distance(guest.pos,mark.point) > 0.01 {
          if mark.action == .duet && run.state == .live { continue }
          if let route = approach(guest.pos,mark.point) { guest.route = route }
          else if mark.required { hold(run, "A route is blocked."); return }
        }
      }
    }
    if run.state == .assembling {
      guard now >= run.cue.at, run.marks.allSatisfy({ i,mark in
        !mark.required || (people[i].route.isEmpty && distance(people[i].pos,mark.point) < 0.01)
      }) else { return }
      run.state = .live
      if run.event.opensBalcony == true { mood.balcony = true }
      record("Reception", run.event.live)
      say(run.event.live, 3)
      signal(run.event.live)
    }
    run.clock += dt
    for (i,mark) in run.marks where people[i].route.isEmpty {
      people[i].activity = mark.action.activity
      people[i].dancing = mark.action == .duet
    }
    if run.clock >= run.nextFlash && run.marks.values.contains(where: { $0.action == .camera }) {
      director.flashUntil = elapsed + 0.14
      run.nextFlash += 5.2
    }
    performOpportunity(run,dt)
  }

  private func performOpportunity(_ run: Performance, _ dt: Double) {
    guard let op = dream.mission.opportunity, op.during == run.cue.id, run.clock >= op.after,
      !opened.contains("observed") else { return }
    let i = dream.answer, actor = people[i]
    if !run.opportunityStarted {
      guard actor.directedUntil <= elapsed, channel != i else { return }
      let anchor = places[op.place]!
      let q = routes.point(routes.nearest(anchor))
      guard distance(q,anchor) < 1.6, let route = approach(actor.pos,q) else { return }
      assign(i, Mark(point:q, action:op.action,required:false),run,route)
      actor.activity = "Stepping away"
      run.opportunityStarted = true
      record(names[i],"Slipped away → " + op.place)
    }
    guard let mark = run.marks[i], mark.action == op.action,
      actor.route.isEmpty, distance(actor.pos,mark.point) < 0.08 else { return }
    run.opportunityTime += dt
    let gap = distance(actor.pos,p)
    let facing = simd_dot(actor.pos - p, Point(-sin(yaw),-cos(yaw)))
    if !mood.dark && gap < 5.8 && facing > 0.78 * gap && routes.visible(p, actor.pos) {
      run.sight += dt
    } else { run.sight = 0 }
    if run.sight > 0.85 {
      let text = dream.fill(op.seen)
      notes.append(text)
      opened.insert("observed")
      record("Witnessed", text)
      say(text, 7)
    }
  }
}
