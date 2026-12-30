import SceneKit

func checkSituations(_ game: Game, _ shot: (String) -> Void) {
  func verify(_ ok: Bool, _ message: String, _ line: Int = #line) {
    guard !ok else { return }
    print("Situation check failed", line, message, "at", game.elapsed)
    game.stop()
    exit(1)
  }
  func advance(_ seconds: Int) {
    for frame in 0..<(seconds * 30) {
      game.elapsed += 1.0 / 30
      game.step(0)
      game.movePeople(1.0 / 30)
      if frame >= (seconds * 30) - 18 {
        game.echoes.capture(game.people, game.p, game.elapsed, game.r.tension)
      }
    }
    game.sync()
  }
  func edit(_ source: String) {
    verify(game.setWorld(evaluate(source, game.mood)!, 0).ok, source)
  }

  // E155B. A carpet fire outlived the start cue by one second.
  game.restart(1737324)
  game.elapsed = 179
  game.r.ticks = 179 * 30
  edit("ignite(1,2)")
  advance(2)
  verify(!game.status.stringValue.contains("First dance"), "HUD promises a dance during evacuation")
  edit("extinguish()")
  advance(24)
  let couple = game.people.prefix(2)
  verify(couple.allSatisfy { $0.dancing && $0.route.isEmpty }, "couple never took the floor")
  verify(distance(couple[0].pos, couple[1].pos) < 1.1, "dance partners too far apart")
  shot("delayed")
  game.p = Point(0,2.6)
  game.pitch = -0.24
  var gap:Float = 0
  for j in 0..<180 {
    game.elapsed += 1/30.0
    game.step(0)
    game.movePeople(1/30.0)
    game.echoes.capture(game.people, game.p, game.elapsed, game.r.tension)
    for k in 0...1 {
      gap = max(gap, simd_distance(couple[0].model.palms[k],couple[1].model.palms[1-k]))
    }
    if j == 20 || j == 90 || j == 170 { shot("duet" + String(j)) }
  }
  print("Maximum palm separation",gap)
  verify(gap < 0.025, "open hold broke")
  verify(!game.decide(4,"invite","Mira","Moving to the terrace"), "invitation stole a partner")
  verify(!game.decide(0,"visit","garage","Leaving"),"auto decision stole a dancer")
  verify(!game.opened.contains("observed"),"remote observation")
  game.p = Point(-0.2, 15.6)
  advance(10)
  print("Observing",game.people[game.dream.answer].pos,game.people[game.dream.answer].activity,game.director.status,game.director.current?.sight ?? -1,game.director.current?.opportunityTime ?? -1)
  shot("key")
  verify(game.opened.contains("observed"),"witnessed action missing")
  edit("ignite(0,1)")
  verify(!couple[0].dancing && couple[0].escape != nil,"dancers failed to evacuate")
  advance(1)
  edit("extinguish()")
  game.restart(1737324)
  verify(game.director.current == nil && game.director.pending.count == 4,"schedule leaked across restart")
  verify(evaluate("stage('unwritten')",game.mood) == nil,"unknown event accepted")
  verify(evaluate("stage('dance','moon')",game.mood) == nil,"unknown venue accepted")
  edit("postpone('toast',12)")
  verify(game.director.pending.first?.at == 72,"delay ignored")
  edit("cancel('toast')")
  verify(game.director.pending.first?.id == "portrait","toast still pending")
  verify(game.quickEffect("Start the first dance!"),"immediate dance request")
  verify(game.director.current?.state == .assembling && !game.people[0].dancing,"premature performance")
  advance(9)
  verify(game.people[0].dancing && game.people[1].dancing, "immediate request ignored")
  shot("firstDance")
  game.p = [0,2.3]
  game.pitch = -0.17
  advance(2)
  shot("firstDanceNear")
  edit("gather('Mira','garden')")
  verify(!game.people[0].dancing && game.director.current?.state == .waiting, "explicit redirection ignored")
  advance(6)
  verify(game.people[0].pos.y < -7 && !game.people[0].dancing,"direction overridden")
  edit("cancel('dance')")
  game.restart(1737324)
  edit("stage('toast')")
  advance(10)
  game.p = [0,-2.72]
  game.pitch = -0.22
  shot("salute")
  verify(game.people[1].model.propInHand == .flute, "missing glass")
  edit("stage('portrait')")
  advance(10)
  game.p = [1.1,4.93]
  game.yaw = 0.2
  game.pitch = -0.115
  shot("group")
  print("Group",game.people.prefix(3).map { ($0.pos,$0.route.count) },game.director.status)
  verify(game.people[2].model.propInHand == .camera && game.director.current?.state == .live,"camera missing")
  edit("w.dark=true")
  advance(1)
  verify(game.director.current?.state == .waiting, "photograph in darkness")
  edit("w.dark=false")
  advance(3)
  verify(game.director.current?.state == .live, "no recovery after blackout")
  game.restart(1737325)
  verify(game.r.deadline == 270*30,"alternate programme clock")
  advance(37)
  verify(game.director.current?.state == .live && game.director.current?.cue.location == "garden",
         "alternative opening failed")
  game.p = Point(0,-8.45)
  shot("gardenGroup")
  print("Interruption, observation, casting, on-demand events and garden opening passed")
}
