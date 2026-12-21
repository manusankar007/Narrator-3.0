package com.narrator.audio

import android.Manifest
import android.content.pm.PackageManager
import android.os.Build
import android.os.Bundle
import android.view.WindowManager
import androidx.activity.ComponentActivity
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.compose.setContent
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.runtime.LaunchedEffect
import androidx.core.content.ContextCompat
import androidx.lifecycle.lifecycleScope

class MainActivity : ComponentActivity() {
    private lateinit var controller: NarratorController

    private val notificationPermLauncher =
        registerForActivityResult(ActivityResultContracts.RequestPermission()) { _ -> }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        controller = NarratorController(applicationContext, lifecycleScope)
        controller.connect()

        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            val granted = ContextCompat.checkSelfPermission(
                this,
                Manifest.permission.POST_NOTIFICATIONS
            ) == PackageManager.PERMISSION_GRANTED
            if (!granted) {
                notificationPermLauncher.launch(Manifest.permission.POST_NOTIFICATIONS)
            }
        }

        setContent {
            val folderPicker = rememberLauncherForActivityResult(
                ActivityResultContracts.OpenDocumentTree()
            ) { uri ->
                uri?.let { controller.addRootFolder(it) }
            }
            val filePicker = rememberLauncherForActivityResult(
                ActivityResultContracts.OpenMultipleDocuments()
            ) { uris ->
                if (uris.isNotEmpty()) controller.addAudioFiles(uris)
            }

            // Keep the screen awake while scanning so Android/OEM firewalls don't freeze
            // Google Drive's provider in APP_BACKGROUND mid-scan.
            LaunchedEffect(controller.scanning) {
                if (controller.scanning) {
                    window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
                } else {
                    window.clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
                }
            }

            NarratorAppScreen(
                ctl = controller,
                onPickFolder = { folderPicker.launch(null) },
                onPickFiles = {
                    filePicker.launch(arrayOf("audio/*", "application/ogg", "application/mp4"))
                }
            )
        }
    }

    override fun onResume() {
        super.onResume()
        controller.onAppForeground()
    }

    override fun onDestroy() {
        controller.release()
        super.onDestroy()
    }
}
