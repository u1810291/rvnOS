//! Names, argument blocks and the initial stack.

use proc::{ArgBlock, ArgError, MAX_ARG_BYTES, MAX_ARGS, Name, stack_image};

const TOP: u64 = 0x80_0000_0000;

#[test]
fn names_are_short_printable_and_copy() {
    assert_eq!(Name::new(b"init").as_str(), "init");
    assert_eq!(Name::new(b"0123456789abcdefgh").as_str(), "0123456789abcde");
    assert_eq!(Name::new(b"a\x1b[2J\n\xff").as_str(), "a?[2J??");
    assert_eq!(Name::new(b"").as_str(), "");
    assert_eq!(Name::of_path(b"/sbin/init").as_str(), "init");
    assert_eq!(Name::of_path(b"/bin/args/").as_str(), "args");
    assert_eq!(Name::of_path(b"/"), Name::UNKNOWN);
    assert_eq!(format!("{:<6}|", Name::from("ab")), "ab    |");
    assert_eq!(format!("{:?}", Name::from("ab")), "\"ab\"");
}

#[test]
fn blocks_are_parsed_within_the_limits() {
    let empty = ArgBlock::parse(Vec::new()).unwrap();
    assert_eq!(empty.count(), 0);
    assert_eq!(empty.iter().count(), 0);

    let three = ArgBlock::parse(b"a\0\0b c\0".to_vec()).unwrap();
    assert_eq!(three.count(), 3);
    assert_eq!(three.iter().collect::<Vec<_>>(), [&b"a"[..], b"", b"b c"]);

    assert_eq!(
        ArgBlock::parse(b"a\0b".to_vec()),
        Err(ArgError::Unterminated)
    );
    assert_eq!(
        ArgBlock::parse(vec![0; MAX_ARGS]).map(|a| a.count()),
        Ok(64)
    );
    assert_eq!(
        ArgBlock::parse(vec![0; MAX_ARGS + 1]),
        Err(ArgError::TooMany)
    );
    let mut long = vec![b'x'; MAX_ARG_BYTES];
    long[MAX_ARG_BYTES - 1] = 0;
    assert!(ArgBlock::parse(long.clone()).is_ok());
    long.push(0);
    assert_eq!(ArgBlock::parse(long), Err(ArgError::TooLong));
}

#[test]
fn pushing_respects_the_same_limits() {
    let mut args = ArgBlock::new();
    assert_eq!(args.push(b"a\0b"), Err(ArgError::Nul));
    assert_eq!(args.push(&[b'x'; MAX_ARG_BYTES]), Err(ArgError::TooLong));
    args.push_decimal(0).unwrap();
    args.push_decimal(u64::MAX).unwrap();
    assert_eq!(
        args.iter().collect::<Vec<_>>(),
        [&b"0"[..], b"18446744073709551615"]
    );
    while args.count() < MAX_ARGS {
        args.push(b"").unwrap();
    }
    assert_eq!(args.push(b""), Err(ArgError::TooMany));
    let mut full = ArgBlock::new();
    full.push(&[b'x'; MAX_ARG_BYTES - 1]).unwrap();
    assert_eq!(full.push(b""), Err(ArgError::TooLong));
}

fn word(image: &proc::StackImage, address: u64) -> u64 {
    let at = (address - image.sp) as usize;
    u64::from_le_bytes(image.bytes[at..at + 8].try_into().unwrap())
}

#[test]
fn the_stack_holds_argv_and_the_strings() {
    let mut args = ArgBlock::new();
    for arg in [&b"/bin/args"[..], b"", b"two  words "] {
        args.push(arg).unwrap();
    }
    let image = stack_image(&args, TOP, 4096).unwrap();
    assert_eq!(image.argc, 3);
    assert_eq!(image.argv, image.sp);
    assert_eq!(image.sp % 16, 0);
    assert_eq!(image.sp + image.bytes.len() as u64, TOP);
    for (i, arg) in args.iter().enumerate() {
        let pointer = word(&image, image.argv + 8 * i as u64);
        assert!(pointer >= image.argv + 8 * 4, "string below the table");
        let at = (pointer - image.sp) as usize;
        assert_eq!(&image.bytes[at..at + arg.len()], arg);
        assert_eq!(image.bytes[at + arg.len()], 0);
    }
    assert_eq!(word(&image, image.argv + 24), 0, "argv ends in a null");
}

#[test]
fn no_arguments_still_give_a_null_terminated_argv() {
    let image = stack_image(&ArgBlock::new(), TOP, 4096).unwrap();
    assert_eq!((image.argc, image.sp), (0, TOP - 16));
    assert_eq!(image.bytes, vec![0; 16]);
}

#[test]
fn what_does_not_fit_is_refused() {
    let mut args = ArgBlock::new();
    args.push(&[b'x'; 100]).unwrap();
    assert_eq!(stack_image(&args, TOP, 100), Err(ArgError::DoesNotFit));
    assert_eq!(stack_image(&args, 64, 4096), Err(ArgError::DoesNotFit));
    assert_eq!(stack_image(&args, 105, 4096), Err(ArgError::DoesNotFit));
}
