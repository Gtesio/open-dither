package io.github.gtesio.ditherforge;

import android.app.Activity;
import android.content.Intent;
import android.os.Bundle;
import android.os.Process;

/** Runs in its own process, only to start MainActivity again in a new one. */
public class RestartActivity extends Activity {
    @Override
    protected void onCreate(Bundle savedInstanceState) {
        super.onCreate(savedInstanceState);
        // Android may already be bringing the old one back: do not clear the task, as
        // destroying it would end the new process too.
        startActivity(new Intent(this, MainActivity.class)
                .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK));
        finish();
        Process.killProcess(Process.myPid());
    }
}
