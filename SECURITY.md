# Security

BoardView reads files that may come from anyone, so a file that crashes it, makes it hang or
gets it to do anything beyond showing a board is worth reporting.

It writes to a KiCad file only when you save, after it has put a copy of the old version in its own folder. While you have changes that
aren't saved, it leaves a small lock file beside the board or the first sheet. Any way to make it write something else,
or somewhere else, is worth reporting too. It sends nothing of your files anywhere.

Please report security problems privately: on GitHub, open the **Security** tab of this repository and
choose **Report a vulnerability**. Include the file or the steps that show the problem. Don't
open a public issue for it.

This is a spare-time project, so there is no promised response time. Fixes go to the latest
version only.
