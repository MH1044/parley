// The callback class the `tts` crate's Android backend (Android's TextToSpeech) looks up by name
// when the app's library loads; without it the app stops at start. Its shape is fixed by the
// crate's native methods (Java_rs_tts_Bridge_*), as in the crate's own Android example (tts, MIT).
package rs.tts;

import android.speech.tts.TextToSpeech;
import android.speech.tts.UtteranceProgressListener;

public class Bridge extends UtteranceProgressListener implements TextToSpeech.OnInitListener {
    public int backendId;

    public Bridge(int backendId) {
        this.backendId = backendId;
    }

    public native void onInit(int status);

    public native void onStart(String utteranceId);

    public native void onStop(String utteranceId, Boolean interrupted);

    public native void onDone(String utteranceId);

    public native void onError(String utteranceId);
}
