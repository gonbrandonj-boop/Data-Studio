#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::*;
use crate::legacy::world;

#[test]
fn a_client_is_one_profile_by_its_index_and_none_by_a_number_no_client_has() {
    assert_eq!(Profile::by_index(0), Some(Profile::Episodes4To6));
    assert_eq!(Profile::by_index(1), Some(Profile::Episode8));
    assert_eq!(Profile::by_index(2), None);
    for p in Profile::ALL {
        assert_eq!(Profile::of(p.episode8()), p);
    }
    assert_ne!(Profile::Episodes4To6.name(), Profile::Episode8.name());
}

#[test]
fn each_profile_says_its_rule_for_the_same_formats_and_no_two_rules_are_one() {
    let (old, new) = (
        Profile::Episodes4To6.differences(),
        Profile::Episode8.differences(),
    );
    for (i, format) in FORMATS.iter().enumerate() {
        assert_eq!((old[i].format, new[i].format), (*format, *format));
        assert_ne!(
            old[i].rule, new[i].rule,
            "{format} is listed as a difference"
        );
    }
}

/// The `.wld` difference listed is the one the reader makes: a dungeon with no row, 688 bytes, whose twelve bytes
/// after the effects are three counts of 0 to Episode 8.
#[test]
fn the_wld_reader_takes_the_profile_where_the_list_says_it_differs() {
    let mut map = b"DUN\0".to_vec();
    // The layout's name, seven placement lists and the MANI lists with nothing in them, the effect file's name
    // and no effect.
    map.extend(vec![0u8; 256 + 64 + 256 + 4]);
    let after_effects = map.len();
    map.extend(vec![0u8; 688 - after_effects]);
    for p in Profile::ALL {
        assert!(world::read_wld(&map, p.episode8()).is_ok(), "{}", p.name());
    }
    // A 1 there is one moving object's name to Episode 8, which the file does not hold; to the others it is
    // one of twelve bytes passed over.
    map[after_effects] = 1;
    assert!(world::read_wld(&map, Profile::Episodes4To6.episode8()).is_ok());
    assert!(world::read_wld(&map, Profile::Episode8.episode8()).is_err());
    // An FL2 field is refused by Episode 8's rule in words of its own.
    let fl2 = world::read_wld(b"FL2\0\0\0\0\0", true)
        .unwrap_err()
        .to_string();
    assert!(fl2.contains("FL2"), "{fl2}");
}
