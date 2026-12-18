# The plugin class is created by name from Rust, and the tts crate finds rs.tts.Bridge by name
# when the app's library loads, so a minified build keeps both.
-keep class org.parley.android.ParleyPlugin { *; }
-keep class rs.tts.Bridge { *; }
