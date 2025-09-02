# ExifChecker
This tool checks for image files in the given directory that have EXIF geolocation tags.

It was written to be used alongside static site generators in CI to ensure your don't accidentally leak your location!

# Usage
`exifchecker (check|scrub) path/to/file/or/directory`

`check` will recursively walk the directories specified and print/exit with a nonzero status if any GPS-related EXIF tags.

`scrub` will actually remove the tags. This will modify the image files in place, so watch out for that!

# Disclaimer
Not for use in safety-critical situations. Might eat your laundry.


