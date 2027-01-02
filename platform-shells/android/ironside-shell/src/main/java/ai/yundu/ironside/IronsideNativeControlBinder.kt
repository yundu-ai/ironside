package ai.yundu.ironside

import android.app.DatePickerDialog
import android.content.Context
import android.content.res.ColorStateList
import android.graphics.Color
import android.graphics.drawable.GradientDrawable
import android.text.Editable
import android.text.InputType
import android.text.TextWatcher
import android.text.method.PasswordTransformationMethod
import android.view.Gravity
import android.view.View
import android.view.inputmethod.BaseInputConnection
import android.view.inputmethod.EditorInfo
import android.widget.AdapterView
import android.widget.ArrayAdapter
import android.widget.Button
import android.widget.EditText
import android.widget.Spinner
import android.widget.Switch
import org.json.JSONObject
import java.util.Locale
import kotlin.math.roundToInt

/**
 * View state & 6-control `.native()` binding helper (`EditText`, `DatePickerDialog` trigger
 * `Button`, `Spinner`, `Switch`) with dual-check (`mount_instance_id` + monotonic
 * `event_sequence`/`sync_revision`) write-back guard used by `IronsideNativeIslandHost`.
 */
internal class HostedNativeControl(
    val id: Long,
    val kindTag: String,
    val mountInstanceId: Long,
    val view: View,
) {
    var active: Boolean = true
    var lastAppliedSyncRevision: Long = 0L
    var lastEmittedEventSequence: Long = 0L
    var programmaticUpdate: Boolean = false
    var minVal: Double = 0.0
    var maxVal: Double = 100.0
    var precision: Int = 0
    var year: Int = 2026
    var month: Int = 1
    var day: Int = 1
    var optionValues: List<String> = emptyList()
    var optionLabels: List<String> = emptyList()

    fun nextEventSequence(): Long {
        lastEmittedEventSequence += 1L
        if (lastEmittedEventSequence <= 0L) lastEmittedEventSequence = 1L
        return lastEmittedEventSequence
    }
}

internal object IronsideNativeControlBinder {
    @Suppress("UseSwitchCompatOrMaterialCode")
    fun createControlEntry(
        context: Context,
        id: Long,
        kindTag: String,
        mountInstanceId: Long,
        onFocusStateChanged: (HostedNativeControl, Boolean) -> Unit,
        onDispatchEvent: (JSONObject) -> Unit,
    ): HostedNativeControl {
        val view: View = when (kindTag) {
            "text_input", "number_input" -> EditText(context).apply {
                isSingleLine = true
                textSize = 15f
                setPadding(24, 10, 24, 10)
            }
            "text_area" -> EditText(context).apply {
                isSingleLine = false
                gravity = Gravity.TOP or Gravity.START
                inputType = InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_FLAG_MULTI_LINE
                textSize = 15f
                setPadding(24, 16, 24, 16)
            }
            "date_picker" -> Button(context).apply {
                isAllCaps = false
                textSize = 14f
            }
            "select" -> Spinner(context)
            "switch" -> Switch(context)
            else -> View(context)
        }

        val entry = HostedNativeControl(id, kindTag, mountInstanceId, view)
        bindControlListeners(context, entry, onFocusStateChanged, onDispatchEvent)
        return entry
    }

    private fun bindControlListeners(
        context: Context,
        entry: HostedNativeControl,
        onFocusStateChanged: (HostedNativeControl, Boolean) -> Unit,
        onDispatchEvent: (JSONObject) -> Unit,
    ) {
        val id = entry.id
        entry.view.setOnFocusChangeListener { _, hasFocus ->
            if (!entry.active) return@setOnFocusChangeListener
            onFocusStateChanged(entry, hasFocus)
        }

        when (val v = entry.view) {
            is EditText -> {
                v.addTextChangedListener(object : TextWatcher {
                    override fun beforeTextChanged(s: CharSequence?, start: Int, count: Int, after: Int) {}
                    override fun onTextChanged(s: CharSequence?, start: Int, before: Int, count: Int) {}
                    override fun afterTextChanged(s: Editable?) {
                        if (!entry.active || entry.programmaticUpdate) return
                        if (s != null && BaseInputConnection.getComposingSpanStart(s) >= 0) return
                        val seq = entry.nextEventSequence()
                        val txt = s?.toString() ?: ""
                        if (entry.kindTag == "number_input") {
                            val parsed = txt.toDoubleOrNull() ?: return
                            val clamped = parsed.coerceIn(entry.minVal, entry.maxVal)
                            onDispatchEvent(
                                JSONObject()
                                    .put("event", "number_changed")
                                    .put("widget_id", id)
                                    .put("value", clamped)
                                    .put("revision", seq)
                                    .put("mount_instance_id", entry.mountInstanceId)
                                    .put("event_sequence", seq)
                            )
                        } else {
                            onDispatchEvent(
                                JSONObject()
                                    .put("event", "text_changed")
                                    .put("widget_id", id)
                                    .put("value", txt)
                                    .put("revision", seq)
                                    .put("mount_instance_id", entry.mountInstanceId)
                                    .put("event_sequence", seq)
                            )
                        }
                    }
                })
                v.setOnEditorActionListener { _, _, _ ->
                    if (!entry.active) return@setOnEditorActionListener false
                    val seq = entry.nextEventSequence()
                    onDispatchEvent(
                        JSONObject()
                            .put("event", "submitted")
                            .put("widget_id", id)
                            .put("value", v.text?.toString() ?: "")
                            .put("mount_instance_id", entry.mountInstanceId)
                            .put("event_sequence", seq)
                    )
                    v.clearFocus()
                    true
                }
            }
            is Button -> if (entry.kindTag == "date_picker") {
                v.setOnClickListener {
                    if (!entry.active) return@setOnClickListener
                    val expectedMountId = entry.mountInstanceId
                    DatePickerDialog(
                        context,
                        { _, selectedYear, zeroBasedMonth, selectedDay ->
                            if (!entry.active || entry.mountInstanceId != expectedMountId) return@DatePickerDialog
                            val month1 = zeroBasedMonth + 1
                            entry.year = selectedYear
                            entry.month = month1
                            entry.day = selectedDay
                            v.text = String.format(Locale.US, "%04d-%02d-%02d", selectedYear, month1, selectedDay)
                            val seq = entry.nextEventSequence()
                            onDispatchEvent(
                                JSONObject()
                                    .put("event", "date_changed")
                                    .put("widget_id", id)
                                    .put("year", selectedYear)
                                    .put("month", month1)
                                    .put("day", selectedDay)
                                    .put("revision", seq)
                                    .put("mount_instance_id", entry.mountInstanceId)
                                    .put("event_sequence", seq)
                            )
                        },
                        entry.year,
                        (entry.month - 1).coerceIn(0, 11),
                        entry.day.coerceIn(1, 31),
                    ).show()
                }
            }
            is Spinner -> {
                v.onItemSelectedListener = object : AdapterView.OnItemSelectedListener {
                    override fun onItemSelected(parent: AdapterView<*>?, view: View?, position: Int, rowId: Long) {
                        if (!entry.active || entry.programmaticUpdate) return
                        val value = entry.optionValues.getOrNull(position) ?: return
                        val seq = entry.nextEventSequence()
                        onDispatchEvent(
                            JSONObject()
                                .put("event", "selection_changed")
                                .put("widget_id", id)
                                .put("value", value)
                                .put("revision", seq)
                                .put("mount_instance_id", entry.mountInstanceId)
                                .put("event_sequence", seq)
                        )
                    }

                    override fun onNothingSelected(parent: AdapterView<*>?) {}
                }
            }
            is Switch -> {
                v.setOnCheckedChangeListener { _, isChecked ->
                    if (!entry.active || entry.programmaticUpdate) return@setOnCheckedChangeListener
                    val seq = entry.nextEventSequence()
                    onDispatchEvent(
                        JSONObject()
                            .put("event", "switch_toggled")
                            .put("widget_id", id)
                            .put("checked", isChecked)
                            .put("revision", seq)
                            .put("mount_instance_id", entry.mountInstanceId)
                            .put("event_sequence", seq)
                    )
                }
            }
        }
    }

    fun applyControlDescriptor(
        context: Context,
        entry: HostedNativeControl,
        descriptor: JSONObject,
        kind: JSONObject,
        density: Float,
    ) {
        val isDark = descriptor.optBoolean("is_dark", false)
        val disabled = kind.optBoolean("disabled", false)
        val syncRev = descriptor.optLong("sync_revision", 0L)
        val ackedSeq = descriptor.optLong("event_sequence", 0L)
        val hasUnackedLocalEdit = entry.lastEmittedEventSequence > 0L && (
            ackedSeq < entry.lastEmittedEventSequence ||
                (ackedSeq == 0L && syncRev <= entry.lastEmittedEventSequence)
            )
        val isComposing = (entry.view as? EditText)?.text?.let {
            BaseInputConnection.getComposingSpanStart(it) >= 0
        } == true
        val skipTextEcho = (entry.view.hasFocus() && hasUnackedLocalEdit) || isComposing
        val skipDiscreteEcho = hasUnackedLocalEdit
        val radiusPx = descriptor.optDouble("corner_radius", 10.0).toFloat().coerceAtLeast(4f) * density
        val accentInt = descriptor.optJSONObject("accent_color")?.let {
            Color.argb(it.optInt("a", 255), it.optInt("r", 38), it.optInt("g", 99), it.optInt("b", 235))
        }

        entry.view.isEnabled = !disabled
        when (val v = entry.view) {
            is EditText -> {
                val bg = GradientDrawable().apply {
                    cornerRadius = radiusPx
                    setColor(if (isDark) 0xF0282C34.toInt() else 0xF5FFFFFF.toInt())
                    setStroke(
                        (1.0f * density).roundToInt().coerceAtLeast(1),
                        if (isDark) 0xFF454B57.toInt() else 0xFFD0D7DE.toInt(),
                    )
                }
                v.background = bg
                v.setTextColor(if (isDark) Color.WHITE else 0xFF14181F.toInt())
                v.setHintTextColor(if (isDark) 0xFF9BA3B0.toInt() else 0xFF6E7781.toInt())
                if (entry.kindTag == "number_input") {
                    entry.minVal = kind.optDouble("min", 0.0)
                    entry.maxVal = kind.optDouble("max", 100.0)
                    entry.precision = kind.optInt("precision", 0).coerceAtLeast(0)
                    v.inputType = if (entry.precision > 0) {
                        InputType.TYPE_CLASS_NUMBER or InputType.TYPE_NUMBER_FLAG_DECIMAL or InputType.TYPE_NUMBER_FLAG_SIGNED
                    } else {
                        InputType.TYPE_CLASS_NUMBER or InputType.TYPE_NUMBER_FLAG_SIGNED
                    }
                    v.transformationMethod = null
                    if (!skipTextEcho && kind.has("value") && !kind.isNull("value")) {
                        val formatted = String.format(Locale.US, "%.${entry.precision}f", kind.optDouble("value", 0.0))
                        if (v.text?.toString() != formatted) {
                            entry.programmaticUpdate = true
                            v.setText(formatted)
                            v.setSelection(formatted.length)
                            entry.programmaticUpdate = false
                        }
                    }
                } else {
                    v.hint = kind.optString("placeholder", "")
                    if (entry.kindTag == "text_input") {
                        configureEditTextKeyboard(
                            v,
                            kind.optString("keyboard", "default"),
                            kind.optString("return_key", "default"),
                        )
                    }
                    if (!skipTextEcho && kind.has("value") && !kind.isNull("value")) {
                        val desired = kind.optString("value", "")
                        if (v.text?.toString() != desired) {
                            entry.programmaticUpdate = true
                            v.setText(desired)
                            v.setSelection(desired.length)
                            entry.programmaticUpdate = false
                        }
                    }
                }
            }
            is Button -> if (entry.kindTag == "date_picker") {
                if (!skipDiscreteEcho) {
                    entry.year = kind.optInt("year", entry.year)
                    entry.month = kind.optInt("month", entry.month).coerceIn(1, 12)
                    entry.day = kind.optInt("day", entry.day).coerceIn(1, 31)
                    v.text = String.format(Locale.US, "%04d-%02d-%02d", entry.year, entry.month, entry.day)
                }
                v.setTextColor(if (isDark) Color.WHITE else 0xFF14181F.toInt())
                val bg = GradientDrawable().apply {
                    cornerRadius = radiusPx
                    setColor(if (isDark) 0xFF282C34.toInt() else 0xFFF0F3F7.toInt())
                }
                v.background = bg
            }
            is Spinner -> {
                val opts = kind.optJSONArray("options")
                val values = ArrayList<String>()
                val labels = ArrayList<String>()
                if (opts != null) {
                    for (i in 0 until opts.length()) {
                        val o = opts.optJSONObject(i) ?: continue
                        values.add(o.optString("value", ""))
                        labels.add(o.optString("label", ""))
                    }
                }
                val selectedValue = kind.optString("selected_value", "")
                if (values != entry.optionValues || labels != entry.optionLabels) {
                    entry.optionValues = values
                    entry.optionLabels = labels
                    val adapter = ArrayAdapter(context, android.R.layout.simple_spinner_item, labels)
                    adapter.setDropDownViewResource(android.R.layout.simple_spinner_dropdown_item)
                    entry.programmaticUpdate = true
                    v.adapter = adapter
                    entry.programmaticUpdate = false
                }
                val idx = entry.optionValues.indexOf(selectedValue)
                if (!skipDiscreteEcho && idx >= 0 && v.selectedItemPosition != idx) {
                    entry.programmaticUpdate = true
                    v.setSelection(idx, false)
                    entry.programmaticUpdate = false
                }
            }
            is Switch -> {
                if (accentInt != null) {
                    v.thumbTintList = ColorStateList.valueOf(accentInt)
                }
                val checked = kind.optBoolean("checked", false)
                if (!skipDiscreteEcho && v.isChecked != checked) {
                    entry.programmaticUpdate = true
                    v.isChecked = checked
                    entry.programmaticUpdate = false
                }
            }
        }
    }

    private fun configureEditTextKeyboard(edit: EditText, keyboard: String, returnKey: String) {
        val (inputType, isPassword) = when (keyboard) {
            "email" -> (InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_VARIATION_EMAIL_ADDRESS) to false
            "url" -> (InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_VARIATION_URI) to false
            "number" -> InputType.TYPE_CLASS_NUMBER to false
            "decimal" -> (InputType.TYPE_CLASS_NUMBER or InputType.TYPE_NUMBER_FLAG_DECIMAL) to false
            "phone" -> InputType.TYPE_CLASS_PHONE to false
            "password" -> (InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_VARIATION_PASSWORD) to true
            else -> InputType.TYPE_CLASS_TEXT to false
        }
        if (edit.inputType != inputType) {
            edit.inputType = inputType
        }
        edit.transformationMethod = if (isPassword) PasswordTransformationMethod.getInstance() else null
        edit.imeOptions = when (returnKey) {
            "done" -> EditorInfo.IME_ACTION_DONE
            "go" -> EditorInfo.IME_ACTION_GO
            "next" -> EditorInfo.IME_ACTION_NEXT
            "search" -> EditorInfo.IME_ACTION_SEARCH
            "send" -> EditorInfo.IME_ACTION_SEND
            else -> EditorInfo.IME_ACTION_UNSPECIFIED
        } or EditorInfo.IME_FLAG_NO_EXTRACT_UI
    }
}
