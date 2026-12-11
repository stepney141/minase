use super::*;

#[test]
fn solved_heights_round_trip_separately_from_search_numbers() {
    let mut table = Table::new(2).unwrap();
    table.advance();
    for (claim, numbers) in [
        (Claim::Proof, Numbers::PROVED),
        (Claim::Disproof, Numbers::DISPROVED),
    ] {
        for height in [0, FINITE_MAX, FINITE_MAX + 1, u32::MAX] {
            assert!(!table.store(0, Record::solved(claim, height)));
            assert_eq!(
                table.lookup(0),
                Some(Record {
                    numbers,
                    height: Some(height.min(FINITE_MAX)),
                })
            );
            table.advance();
        }
    }
    assert!(!table.store(0, Record::UNEXPANDED));
    assert_eq!(
        table.lookup(0),
        Some(Record {
            numbers: Numbers::UNEXPANDED,
            height: None
        })
    );
}

#[test]
fn the_same_claim_keeps_the_shortest_height_but_an_opposite_claim_replaces_it() {
    let mut table = Table::new(2).unwrap();
    table.advance();
    for claim in [Claim::Proof, Claim::Disproof] {
        for (height, expected) in [(5, 5), (7, 5), (2, 2)] {
            assert!(!table.store(0, Record::solved(claim, height)));
            assert_eq!(table.lookup(0), Some(Record::solved(claim, expected)));
        }
    }
    assert!(!table.store(0, Record::solved(Claim::Proof, 9)));
    assert_eq!(table.lookup(0), Some(Record::solved(Claim::Proof, 9)));
}

#[test]
fn advancing_and_wrapping_the_generation_hide_old_entries() {
    let mut table = Table::new(2).unwrap();
    assert_eq!(table.lookup(0), None);
    table.advance();
    assert!(!table.store(0, Record::solved(Claim::Proof, 1)));
    table.advance();
    assert_eq!(table.lookup(0), None);
    for _ in 2..=u16::MAX {
        table.advance();
    }
    assert_eq!(table.lookup(0), None);
}
