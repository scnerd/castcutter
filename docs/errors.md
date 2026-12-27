# Error codes

A message that something broke has a code and the cause under it, and a button to report it. A
message that only refuses something ("the show needs a name") has neither.

Codes and causes go into bug reports, which are public. Neither may hold a path, a name, anything
that was said, or an address that the person typed (S8). A code never changes its meaning. A test
checks that this list has every code.

## Connections

The first half says what the app wanted, the second what went wrong.

| First half | What it was for                                |
| ---------- | ---------------------------------------------- |
| `UPDATE`   | Looking for a newer version, or downloading it |
| `MODEL`    | Downloading the speech model                   |
| `LLM`      | The language model of the person's own (L6)    |

| Second half   | What went wrong                                                                        |
| ------------- | -------------------------------------------------------------------------------------- |
| `DNS`         | The server's name has no address: no internet, or a DNS filter                         |
| `TIMEOUT`     | No answer in time                                                                      |
| `REFUSED`     | Something turned the connection down: a firewall, or no server runs there              |
| `UNREACHABLE` | No way to the server: no internet, or this computer's firewall                         |
| `TLS`         | No secure connection: often a firewall or antivirus that opens HTTPS, or a wrong clock |
| `HTTP-404`    | The server answered with this HTTP status, here 404                                    |
| `LOST`        | The connection ended halfway                                                           |
| `NETWORK`     | Anything else. The cause has the details                                               |

## Updates

| Code                  | What went wrong                                                            |
| --------------------- | -------------------------------------------------------------------------- |
| `UPDATE-NO-RELEASE`   | GitHub has no published release with a list of versions (HTTP 404)         |
| `UPDATE-ANSWER`       | What came was not a list of versions: often a sign-in page of the network  |
| `UPDATE-NO-INSTALLER` | The newest version has no installer for this system                        |
| `UPDATE-SIGNATURE`    | The download was not signed with the project's key, or for another version |
| `UPDATE-PASSWORD`     | The password for installing was not given (Linux)                          |
| `UPDATE-FILE`         | The installer could not be written or started                              |
| `UPDATE-FAILED`       | Anything else. The cause is the updater's own name for it                  |

## Speech model and Whisper

| Code             | What went wrong                                                   |
| ---------------- | ----------------------------------------------------------------- |
| `MODEL-DAMAGED`  | The whole model arrived, but is not the right one                 |
| `WHISPER-LOAD`   | Whisper could not load the model: often too little memory         |
| `WHISPER-FAILED` | Whisper stopped while it wrote down a recording                   |
| `LLM-ANSWER`     | The language model answered, but not in the form it was asked for |

## Files

| Code              | What went wrong                                                                 |
| ----------------- | ------------------------------------------------------------------------------- |
| `FILE-NOT-FOUND`  | It is not there                                                                 |
| `FILE-DENIED`     | The system does not allow it                                                    |
| `FILE-IN-USE`     | Another program holds on to it (Windows)                                        |
| `FILE-READ-ONLY`  | The disk cannot be written to                                                   |
| `FILE-DISK-FULL`  | The disk or the person's share of it is full                                    |
| `FILE-EXISTS`     | It is there already                                                             |
| `FILE-SHORT`      | It ends too early                                                               |
| `FILE-DAMAGED`    | It has something that cannot be                                                 |
| `FILE-FAILED`     | Anything else. The cause is the system's own text                               |
| `AUDIO-WAV`       | A WAV in a form that cannot be read or written                                  |
| `AUDIO-FLAC`      | A FLAC in a form that cannot be read                                            |
| `AUDIO-SHORT`     | A clip plays more of a recording than there is                                  |
| `DATA-UNREADABLE` | Something the app keeps, or its page asked for, is not in the form it should be |

## Audition sessions

| Code                  | What went wrong                                                   |
| --------------------- | ----------------------------------------------------------------- |
| `SESSION-XML`         | It is not valid XML                                               |
| `SESSION-INCOMPLETE`  | It lacks something that is needed. The cause says what            |
| `SESSION-UNSUPPORTED` | It has something that cannot be cut safely, such as a looped clip |
| `SESSION-MARKERS`     | Its markers are in an unknown form                                |

## The app itself

| Code          | What went wrong                                                |
| ------------- | -------------------------------------------------------------- |
| `APP-PANIC`   | A bug. The cause is its place in the code                      |
| `APP-OPEN`    | The browser or the file manager did not open                   |
| `PAGE-ERROR`  | A bug in the page. Only in reports, with its place in the code |
| `REPORT-LONG` | A bug report too long for an address. It should not happen     |
