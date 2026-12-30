use dream_layers::{
    Book, Change, Contract, Departure, Depth, HZ, Memory, Method as M, Outcome, Perception as P,
    Picture,
};

fn photo() -> Picture {
    Picture {
        shutter_fired: true,
        enough_light: true,
        subject_framed: true,
        keeper_framed: true,
        subject_saw_result: true,
    }
}

#[test]
fn every_method_works_with_every_memory_and_requires_a_real_return() {
    let book = Book::standard();
    for (events, recalled) in [
        (vec![P::ContactSheet, P::Inscription], Memory::PairedPrints),
        (vec![P::Inscription, P::ContactSheet], Memory::PairedPrints),
        (vec![P::Negative { light_on: true }], Memory::Developed),
        (vec![P::Confession { by_keeper: true }], Memory::Confided),
        (
            vec![P::HiddenPicture {
                saw_keeper_reveal: true,
            }],
            Memory::Observed,
        ),
    ] {
        for method in [M::Timer, M::Reflection, M::StandIn] {
            let mut s = Contract::new(&book);
            let original = s.visit();
            assert!(!s.enter(&book, &book.keeper) && !s.wake());
            assert!(s.enter(&book, &book.subject));
            let first = s.visit();
            assert_eq!(s.show(first, method, photo()), Change::Unchanged);
            assert!(!s.enter(&book, &book.subject));
            assert!(s.enter(&book, &book.keeper));
            assert!(!s.enter(&book, &book.keeper));
            let second = s.visit();
            for &p in &events {
                assert_eq!(s.perceive(original, p), Change::Unchanged);
                assert_eq!(s.perceive(first, p), Change::Unchanged);
                assert_ne!(s.perceive(second, p), Change::Unchanged);
            }
            assert_eq!(s.memory(), Some(recalled));
            assert_eq!(s.show(second, method, photo()), Change::Unchanged);
            assert!(s.wake());
            assert_eq!(s.show(first, method, photo()), Change::Unchanged);
            let back = s.visit();
            for pic in [
                Picture {
                    shutter_fired: false,
                    ..photo()
                },
                Picture {
                    enough_light: false,
                    ..photo()
                },
                Picture {
                    keeper_framed: false,
                    ..photo()
                },
                Picture {
                    subject_framed: false,
                    ..photo()
                },
                Picture {
                    subject_saw_result: false,
                    ..photo()
                },
            ] {
                assert_eq!(s.show(back, method, pic), Change::Unchanged);
            }
            assert_eq!(s.show(back, method, photo()), Change::Imprinted(method));
            assert_eq!(s.invite(back, true), Change::Unchanged);
            assert!(s.wake() && !s.wake());
            assert_eq!(s.invite(original, true), Change::Unchanged);
            assert_eq!(s.depth(), Depth::Hotel);
            let hotel = s.visit();
            assert_eq!(s.invite(hotel, false), Change::Unchanged);
            assert_eq!(s.portrait(hotel, photo()), Change::Unchanged);
            assert_eq!(s.invite(hotel, true), Change::Invited);
            assert_eq!(
                s.portrait(
                    hotel,
                    Picture {
                        keeper_framed: false,
                        ..photo()
                    }
                ),
                Change::Unchanged
            );
            assert_eq!(s.portrait(hotel, photo()), Change::Complete);
            assert_eq!(s.status(), Outcome::Included);
            assert!(!s.enter(&book, &book.subject));
            assert_eq!(s.goal(&book), book.complete);
        }
    }
}

#[test]
fn dark_obstructed_or_unobserved_clues_do_not_leak() {
    let book = Book::standard();
    let mut s = Contract::new(&book);
    for who in [&book.subject, &book.keeper] {
        assert!(s.enter(&book, who));
    }
    for p in [
        P::Confession { by_keeper: false },
        P::Negative { light_on: false },
        P::HiddenPicture {
            saw_keeper_reveal: false,
        },
    ] {
        assert_eq!(s.perceive(s.visit(), p), Change::Unchanged);
    }
    assert!(s.memory().is_none());
    assert_eq!(s.perceive(s.visit(), P::ContactSheet), Change::Clue);
    assert_eq!(s.perceive(s.visit(), P::ContactSheet), Change::Unchanged);
    assert!(s.memory().is_none() && s.wake());
    assert!(s.enter(&book, &book.keeper));
    assert_eq!(
        s.perceive(s.visit(), P::Inscription),
        Change::Recalled(Memory::PairedPrints)
    );
}

#[test]
fn delayed_train_honours_the_edited_clock() {
    let book = Book::standard();
    let mut s = Contract::new(&book);
    s.advance(30000);
    assert!(s.enter(&book, &book.subject));
    let station = s.visit();
    assert_eq!(s.platform_seconds(), Some(book.platform.seconds));
    s.advance(book.platform.seconds * HZ - 1);
    assert!(s.departure(station, Departure::Delay(60)));
    assert_eq!(s.advance(60 * HZ), Change::Unchanged);
    assert_eq!(s.platform_seconds(), Some(1));
    assert!(s.enter(&book, &book.keeper));
    assert_eq!(s.advance(90000), Change::Unchanged);
    assert_eq!(s.platform_seconds(), Some(1));
    assert!(s.wake());
    assert!(!s.departure(station, Departure::Hold));
    assert!(s.departure(s.visit(), Departure::Hold));
    assert_eq!(s.platform_seconds(), None);
    assert_eq!(s.advance(90000), Change::Unchanged);
    assert!(!s.departure(s.visit(), Departure::Delay(600)));
    assert!(!s.departure(s.visit(), Departure::DepartIn(0)));
    assert!(s.departure(s.visit(), Departure::DepartIn(8)));
    assert_eq!(s.advance(8 * HZ - 1), Change::Unchanged);
    assert_eq!(s.advance(1), Change::Missed);
    assert_eq!(s.status(), Outcome::Departed);
    assert!(!s.wake());
    assert!(!s.departure(s.visit(), Departure::Hold));
}

#[test]
fn scene_templates_are_bound_by_role_and_reject_bad_routes() {
    let txt = include_str!("../in_frame.json")
        .replace("Mira", "Vera")
        .replace("Ada", "Alice");
    let book = Book::read(&txt).unwrap();
    let mut state = Contract::new(&book);
    assert!(!state.enter(&book, "Mira"));
    assert!(state.enter(&book, "VERA") && state.enter(&book, "alice"));
    assert!(Book::read(&txt.replace("\"gate\",\"post\"", "\"nowhere\",\"post\"")).is_err());
    assert!(Book::read(&txt.replace("4.48]", "48.0]")).is_err());
}
