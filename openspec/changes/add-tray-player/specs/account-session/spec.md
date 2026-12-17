# Spec Delta

## Purpose

Signs the player into the owner's YouTube Music account by reusing their Chrome session, keeps that
session usable, and keeps it from leaking.

## ADDED Requirements

### Requirement: Sign in with the Chrome session
When no usable session is available, the panel SHALL show a "Sign in with Chrome" button. Pressing it SHALL read the YouTube cookies of Chrome's Default profile and use them as the session.

#### Scenario: First sign-in
- **WHEN** the user is signed in to YouTube in Chrome and presses "Sign in with Chrome"
- **THEN** macOS may ask once for access to Chrome's key in Keychain
- **AND** after access is granted the panel shows the user's playlists

#### Scenario: Not signed in to YouTube in Chrome
- **WHEN** Chrome's Default profile has no YouTube session and the user presses "Sign in with Chrome"
- **THEN** the panel says to sign in to YouTube in Chrome first and keeps the button

#### Scenario: Keychain access denied
- **WHEN** the user denies the Keychain prompt
- **THEN** the panel says access to Chrome's cookies was denied and keeps the button

### Requirement: Session read automatically
On every start the app SHALL read the session from Chrome without a button press if Chrome still holds a YouTube session.

#### Scenario: Restart while signed in
- **WHEN** the app restarts and the user is still signed in to YouTube in Chrome
- **THEN** the panel shows the library without asking to sign in

### Requirement: Session refresh on rejection
When YouTube rejects a request as signed out, the app SHALL re-read the session from Chrome once and retry. If the retry is rejected too, the app SHALL return to the signed-out state.

#### Scenario: Cookies rotated by Google
- **WHEN** a library request is rejected as signed out and Chrome holds a newer session
- **THEN** the request is retried with the newer session and succeeds without user action

#### Scenario: Session gone
- **WHEN** the retry is rejected as well
- **THEN** the panel shows "Sign in with Chrome" and playback of the current track continues

### Requirement: Session is never stored or logged
The session SHALL live only in the app's memory. It SHALL NOT be written to disk in plain text and SHALL NOT appear in logs. A cookie file a subprocess needs SHALL be readable only by the user, SHALL be deleted as soon as the subprocess exits, and SHALL NOT outlive the app: quitting stops such subprocesses and deletes their files, and the next start deletes any a crash left.

#### Scenario: Inspecting disk and logs
- **WHEN** the app has been signed in and playing for a while
- **THEN** no file under the user's home outside Chrome's own profile contains YouTube cookie values
- **AND** the app's log files contain no cookie values or authorization headers

#### Scenario: Quit during an extraction
- **WHEN** the user quits while a stream link is being prepared
- **THEN** no cookie file remains after the app has exited

### Requirement: Single account
The app SHALL use the account Chrome's Default profile is signed in to and SHALL NOT offer account or profile selection.

#### Scenario: Normal use
- **WHEN** the user signs in
- **THEN** the library, likes and Premium status are those of the Chrome Default profile's account
