// Package isodate reads and writes the ISO dates JavaScript's Date does.
package isodate

import (
	"errors"
	"math"
	"regexp"
	"strconv"
	"strings"
	"time"
)

// String is new Date(ms).toISOString().
func String(ms float64) (string, error) {
	if math.IsNaN(ms) || math.Abs(ms) > 8.64e15 {
		return "", errors.New("Invalid time value")
	}
	ms = math.Trunc(ms)
	t := time.UnixMilli(int64(ms)).UTC()
	y := t.Year()
	var year string
	switch {
	case y >= 0 && y <= 9999:
		year = pad(y, 4)
	case y < 0:
		year = "-" + pad(-y, 6)
	default:
		year = "+" + pad(y, 6)
	}
	return year + t.Format("-01-02T15:04:05.000Z"), nil
}

func pad(n, w int) string {
	s := strconv.Itoa(n)
	for len(s) < w {
		s = "0" + s
	}
	return s
}

// Parse is Date.parse for the ISO forms whose meaning is not in doubt:
// a full date-time with a Z or ±hh:mm offset and at most 3 fraction digits.
// ok=false means "ask V8".
var isoRE = regexp.MustCompile(`^(\d{4})-(\d{2})-(\d{2})T(\d{2}):(\d{2})(?::(\d{2})(?:\.(\d{1,3}))?)?(Z|[+-]\d{2}:\d{2})$`)

func Parse(s string) (ms float64, ok bool) {
	m := isoRE.FindStringSubmatch(s)
	if m == nil {
		return 0, false
	}
	atoi := func(x string) int { n, _ := strconv.Atoi(x); return n }
	mo, d, h, mi, sec := atoi(m[2]), atoi(m[3]), atoi(m[4]), atoi(m[5]), atoi(m[6])
	if mo < 1 || mo > 12 || d < 1 || d > 31 || h > 24 || mi > 59 || sec > 59 {
		return 0, false
	}
	if h == 24 && (mi != 0 || sec != 0 || strings.Trim(m[7], "0") != "") {
		return 0, false
	}
	frac := 0
	if m[7] != "" {
		f := m[7]
		for len(f) < 3 {
			f += "0"
		}
		frac = atoi(f)
	}
	// V8 rejects a day past the month's end (2024-02-30): ask it.
	t := time.Date(atoi(m[1]), time.Month(mo), d, h, mi, sec, frac*1e6, time.UTC)
	if t.Day() != d && h != 24 {
		return 0, false
	}
	off := 0
	if m[8] != "Z" {
		oh, om := atoi(m[8][1:3]), atoi(m[8][4:6])
		if oh > 23 || om > 59 {
			return 0, false
		}
		off = (oh*60 + om) * 60
		if m[8][0] == '-' {
			off = -off
		}
	}
	return float64(t.UnixMilli() - int64(off)*1000), true
}
