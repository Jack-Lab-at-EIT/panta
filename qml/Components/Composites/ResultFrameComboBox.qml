// 沿用通用下拉框，为结果帧生成可区分的时间标签。
import QtQuick

ThemedComboBox {
    id: control
    property var times: []
    Accessible.name: qsTranslate("FileExport", "Frame")
    model: {
        const locale = Qt.locale();
        const seconds = qsTranslate("FileExport", "%1 s");
        const distinctTimes = new Set(control.times).size;
        let labels = control.times.map(time => Number(time).toLocaleString(locale, "f", 3));
        for (const precision of [8, 12, 17]) {
            if (new Set(labels).size === distinctTimes)
                break;
            labels = control.times.map(time => Number(time).toLocaleString(locale, "g", precision));
        }
        if (distinctTimes === labels.length)
            return labels.map(time => seconds.arg(time));

        const counts = new Map();
        for (const time of labels)
            counts.set(time, (counts.get(time) ?? 0) + 1);
        const numbered = qsTranslate("FileExport", "Frame %1 · %2");
        return labels.map((time, index) => {
            const label = seconds.arg(time);
            return counts.get(time) === 1 ? label : numbered.arg(index + 1).arg(label);
        });
    }
}
