//! Bounded cover sizes for library thumbnails and larger Home artwork.
pub fn bounds(args: &[String]) -> Result<(u32, u32), &'static str> {
    if args.len() == 2 {
        return Ok((libra2_ui::readerface::THUMB_W, libra2_ui::readerface::THUMB_H));
    }
    if args.len() != 4 { return Err("Expected BOOK OUT.pgm [WIDTH HEIGHT]"); }
    let width = args[2].parse::<u32>().map_err(|_| "Invalid cover width")?;
    let height = args[3].parse::<u32>().map_err(|_| "Invalid cover height")?;
    // At most four MiB of output greyscale pixels, independent of input text.
    if width == 0 || height == 0 || width > 2048 || height > 2048 {
        return Err("Cover dimensions must be between 1 and 2048 pixels");
    }
    Ok((width, height))
}
#[cfg(test)]
mod tests {
    use super::*;
    fn args(words: &[&str]) -> Vec<String> { words.iter().map(|s|s.to_string()).collect() }
    #[test]
    fn existing_thumbnail_call_keeps_its_size() {
        assert_eq!(bounds(&args(&["book.epub","out.pgm"])), Ok((256,339)));
    }
    #[test]
    fn carousel_size_is_explicit() {
        assert_eq!(bounds(&args(&["book.epub","out.pgm","768","1024"])), Ok((768,1024)));
        assert_eq!(bounds(&args(&["book.epub","out.pgm","2048","2048"])), Ok((2048,2048)));
    }
    #[test]
    fn invalid_sizes_never_reach_the_decoder() {
        for value in ["0","-1","2049","999999999999999999999999","bad",""] {
            assert!(bounds(&args(&["book.epub","out.pgm",value,"1024"])).is_err());
            assert!(bounds(&args(&["book.epub","out.pgm","768",value])).is_err());
        }
    }
    #[test]
    fn incomplete_or_extra_arguments_are_rejected() {
        for words in [vec![],vec!["book"],vec!["book","out","768"],vec!["book","out","1","1","extra"]] {
            assert!(bounds(&args(&words)).is_err());
        }
    }
}
