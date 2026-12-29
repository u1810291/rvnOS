use super::*;

const OWNER: u32 = 10;
const GROUP: u32 = 20;

fn who(user: u32, group: u32, groups: &[u32]) -> Credentials {
    Credentials::new(user, group, groups).unwrap()
}

/// The rule, written the plain way.
fn plainly(who: &Credentials, owner: u32, group: u32, mode: u16, access: Access) -> bool {
    let owner_bits = [mode & 0o400 != 0, mode & 0o100 != 0];
    let group_bits = [mode & 0o040 != 0, mode & 0o010 != 0];
    let other_bits = [mode & 0o004 != 0, mode & 0o001 != 0];
    let which = match access {
        Access::Read => 0,
        Access::Execute | Access::Search => 1,
    };
    if who.user() == 0 {
        return match access {
            Access::Read | Access::Search => true,
            Access::Execute => owner_bits[1] || group_bits[1] || other_bits[1],
        };
    }
    if who.user() == owner {
        return owner_bits[which];
    }
    if who.group() == group || who.groups().contains(&group) {
        return group_bits[which];
    }
    other_bits[which]
}

#[test]
fn access_is_decided_as_the_plain_rule_says() {
    let sixteen = |at: usize| {
        let mut groups = [100; MAX_GROUPS];
        groups[at] = GROUP;
        who(11, 21, &groups)
    };
    let callers = [
        who(OWNER, 21, &[]),
        who(11, GROUP, &[]),
        sixteen(0),
        sixteen(MAX_GROUPS - 1),
        who(11, 21, &[22, 23]),
        who(OWNER, GROUP, &[GROUP]),
        Credentials::ROOT,
    ];
    for mode in 0..0o1000 {
        for caller in &callers {
            for access in [Access::Read, Access::Execute, Access::Search] {
                // The type bits that a filesystem stores do not count.
                for mode in [mode, mode | 0o100000] {
                    assert_eq!(
                        may_access(caller, OWNER, GROUP, mode, access),
                        plainly(caller, OWNER, GROUP, mode, access),
                        "{caller:?} {mode:o} {access:?}"
                    );
                }
            }
        }
    }
}

#[test]
fn a_file_of_no_id_belongs_to_nobody() {
    let caller = who(11, 21, &[22]);
    for access in [Access::Read, Access::Execute, Access::Search] {
        assert!(!may_access(&caller, NO_ID, NO_ID, 0o770, access));
        assert!(may_access(&caller, NO_ID, NO_ID, 0o007, access));
    }
}

#[test]
fn only_user_0_and_the_same_user_may_signal() {
    let (a, same, other) = (who(10, 1, &[]), who(10, 2, &[3]), who(11, 1, &[]));
    assert!(may_signal(&a, &same));
    assert!(!may_signal(&a, &other) && !may_signal(&other, &a));
    assert!(may_signal(&Credentials::ROOT, &a));
    assert!(!may_signal(&a, &Credentials::ROOT));
}

#[test]
fn new_refuses_too_many_groups_and_what_is_no_id() {
    let groups = [7; MAX_GROUPS + 1];
    let full = Credentials::new(1, 2, &groups[1..]).unwrap();
    assert_eq!(full.groups(), &groups[1..]);
    assert_eq!((full.user(), full.group(), full.is_root()), (1, 2, false));
    assert_eq!(Credentials::new(1, 2, &groups), None);
    assert_eq!(Credentials::new(NO_ID, 2, &[]), None);
    assert_eq!(Credentials::new(1, NO_ID, &[]), None);
    assert_eq!(Credentials::new(1, 2, &[3, NO_ID]), None);
    assert_eq!(
        Credentials::new(NO_ID - 1, 0, &[]).map(|c| c.user()),
        Some(NO_ID - 1)
    );
    assert_eq!(Credentials::new(0, 0, &[]), Some(Credentials::ROOT));
    assert!(Credentials::ROOT.is_root() && Credentials::ROOT.groups().is_empty());
}

fn record(words: [u32; 20]) -> [u8; RECORD_BYTES] {
    let mut bytes = [0; RECORD_BYTES];
    for (i, word) in words.iter().enumerate() {
        bytes[4 * i..4 * i + 4].copy_from_slice(&word.to_le_bytes());
    }
    bytes
}

#[test]
fn a_record_holds_the_ids() {
    let groups: Vec<u32> = (0..MAX_GROUPS as u32).map(|i| 0x0102_0300 + i).collect();
    for n in 0..=MAX_GROUPS {
        let ids = who(0x0403_0201, 5, &groups[..n]);
        assert_eq!(Credentials::from_record(&ids.to_record()), Some(ids));
    }
    let bytes = who(0x0403_0201, 5, &[6]).to_record();
    assert_eq!(&bytes[..4], [1, 2, 3, 4]);
    let mut words = [0; 20];
    words[..5].copy_from_slice(&[0x0403_0201, 5, 1, 0, 6]);
    assert_eq!(bytes, record(words));
}

#[test]
fn a_wrong_record_is_refused() {
    let mut good = [9; 20];
    good[..4].copy_from_slice(&[1, 2, 16, 0]);
    assert!(Credentials::from_record(&record(good)).is_some());
    let wrong = |at: usize, word: u32| {
        let mut words = good;
        words[at] = word;
        assert_eq!(
            Credentials::from_record(&record(words)),
            None,
            "{at} {word}"
        );
    };
    wrong(0, NO_ID);
    wrong(1, NO_ID);
    wrong(2, 17);
    wrong(2, NO_ID);
    wrong(3, 1);
    wrong(4, NO_ID);
    wrong(19, NO_ID);
}

#[test]
fn places_beyond_the_number_are_not_looked_at() {
    let mut words = [NO_ID; 20];
    words[..5].copy_from_slice(&[1, 2, 1, 0, 3]);
    assert_eq!(
        Credentials::from_record(&record(words)),
        Some(who(1, 2, &[3]))
    );
    words[2] = 0;
    assert_eq!(
        Credentials::from_record(&record(words)),
        Some(who(1, 2, &[]))
    );
}
