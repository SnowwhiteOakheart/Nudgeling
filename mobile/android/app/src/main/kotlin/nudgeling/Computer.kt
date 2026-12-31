package nudgeling

import android.Manifest
import android.content.pm.PackageManager
import android.os.Build
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.Button
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp

/** Pairing with the computer, and where the figure is. */
@Composable
internal fun Computer(home: Home, act: (String, String) -> Unit) {
    Surface(Modifier.fillMaxWidth(), shape = MaterialTheme.shapes.large) {
        Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            if (home.isPaired) Paired(home, act) else Pairing(home, act)
            val problem = when (home.problem) {
                "nobody_there" -> R.string.nobody_there
                "wrong_code" -> R.string.wrong_code
                "no_space" -> R.string.no_space
                "no_figure" -> R.string.no_figure
                else -> null
            }
            problem?.let { Text(stringResource(it), color = MaterialTheme.colorScheme.error) }
        }
    }
}

@Composable
private fun Paired(home: Home, act: (String, String) -> Unit) {
    val state = if (home.isConnected) R.string.connected else R.string.searching
    Text(stringResource(state, home.computer), style = MaterialTheme.typography.titleSmall)
    home.progress?.let {
        Text(stringResource(R.string.figure_comes), style = MaterialTheme.typography.bodySmall)
        LinearProgressIndicator({ it }, Modifier.fillMaxWidth())
    }
    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        if (home.place == "here") {
            Button({ act("go", "") }) { Text(stringResource(R.string.go)) }
        } else {
            Come(home, act)
        }
        TextButton({ act("unpair", "") }) { Text(stringResource(R.string.unpair)) }
    }
}

/** Calls the figure over. */
@Composable
internal fun Come(home: Home, act: (String, String) -> Unit) {
    Button({ act("come", "") }, enabled = home.canCome) {
        Text(stringResource(if (home.isComing) R.string.comes else R.string.come))
    }
}

@Composable
private fun Pairing(home: Home, act: (String, String) -> Unit) {
    var code by rememberSaveable { mutableStateOf("") }
    var address by rememberSaveable { mutableStateOf("") }
    val context = LocalContext.current
    val pair = { act("pair", code + "\n" + address) }
    // Refused, it still works with some networks; otherwise nobody is found.
    val asks = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { pair() }

    Text(stringResource(R.string.pair_title), style = MaterialTheme.typography.titleSmall)
    Text(stringResource(R.string.pair_hint), style = MaterialTheme.typography.bodySmall)
    OutlinedTextField(
        code,
        { code = it },
        Modifier.fillMaxWidth(),
        label = { Text(stringResource(R.string.code)) },
        singleLine = true,
        keyboardOptions = KeyboardOptions(
            capitalization = KeyboardCapitalization.Characters,
            autoCorrectEnabled = false,
            keyboardType = KeyboardType.Ascii,
            imeAction = ImeAction.Next,
        ),
    )
    OutlinedTextField(
        address,
        { address = it },
        Modifier.fillMaxWidth(),
        label = { Text(stringResource(R.string.address)) },
        singleLine = true,
        keyboardOptions = KeyboardOptions(autoCorrectEnabled = false, keyboardType = KeyboardType.Uri),
    )
    Button(
        {
            val isAllowed = Build.VERSION.SDK_INT < 37 ||
                context.checkSelfPermission(Manifest.permission.ACCESS_LOCAL_NETWORK) == PackageManager.PERMISSION_GRANTED
            if (isAllowed) pair() else asks.launch(Manifest.permission.ACCESS_LOCAL_NETWORK)
        },
        enabled = code.isNotBlank() && !home.isPairing,
    ) {
        Text(stringResource(if (home.isPairing) R.string.pairs else R.string.pair))
    }
}

/** The talk with the figure, wherever it is. */
@Composable
internal fun Chat(home: Home, act: (String, String) -> Unit) {
    var text by rememberSaveable { mutableStateOf("") }
    val state = rememberLazyListState()
    LaunchedEffect(home.lines.size, home.thinks) {
        val count = home.lines.size + if (home.thinks) 1 else 0
        if (count > 0) state.animateScrollToItem(count - 1)
    }
    val says = {
        if (text.isNotBlank()) {
            act("say", text)
            text = ""
        }
    }
    Surface(Modifier.fillMaxWidth(), shape = MaterialTheme.shapes.large) {
        Column(Modifier.padding(12.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            LazyColumn(
                Modifier.fillMaxWidth().heightIn(max = 220.dp),
                state,
                verticalArrangement = Arrangement.spacedBy(6.dp),
            ) {
                items(home.lines) { Line(it) }
                if (home.thinks) item { Text("…", style = MaterialTheme.typography.bodyLarge) }
            }
            if (!home.isConnected) {
                Text(stringResource(R.string.needs_computer), style = MaterialTheme.typography.bodySmall)
            }
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                OutlinedTextField(
                    text,
                    { text = it },
                    Modifier.weight(1f),
                    placeholder = { Text(stringResource(R.string.write)) },
                    enabled = home.isConnected,
                    maxLines = 3,
                    keyboardOptions = KeyboardOptions(
                        capitalization = KeyboardCapitalization.Sentences,
                        imeAction = ImeAction.Send,
                    ),
                    keyboardActions = KeyboardActions(onSend = { says() }),
                )
                Button(says, enabled = home.isConnected && text.isNotBlank()) { Text(stringResource(R.string.send)) }
            }
        }
    }
}

@Composable
private fun Line(line: Home.Line) {
    val colors = MaterialTheme.colorScheme
    Row(Modifier.fillMaxWidth(), if (line.isUser) Arrangement.End else Arrangement.Start) {
        Surface(
            color = if (line.isUser) colors.primaryContainer else colors.secondaryContainer,
            shape = MaterialTheme.shapes.medium,
        ) {
            Text(line.text, Modifier.padding(horizontal = 12.dp, vertical = 8.dp))
        }
    }
}
