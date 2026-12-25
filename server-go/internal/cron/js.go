package cron

import (
	"bytes"
	"errors"
	"math"
	"regexp"
	"strconv"
	"strings"
	"time"
	"unicode/utf16"

	"github.com/yetone/alma/server-go/internal/isodate"
	"github.com/yetone/alma/server-go/internal/jsonx"
)

// JS semantics the Node CronService relies on, one helper each.

// undefinedT is JS undefined, as opposed to JSON null (nil).
type undefinedT struct{}

var undefined any = undefinedT{}

func isUndef(v any) bool { _, ok := v.(undefinedT); return ok }

// nullish is v == null (undefined or null).
func nullish(v any) bool { return v == nil || isUndef(v) }

// get is v?.[key]: undefined when v is not an object or lacks the key.
func get(v any, key string) any {
	if o, ok := jsonx.AsObject(v); ok {
		if x, ok := o.Get(key); ok {
			return x
		}
	}
	return undefined
}

// truthy is JS truthiness (undefined is falsy).
func truthy(v any) bool { return !isUndef(v) && jsonx.Truthy(v) }

// set stores v unless it is undefined (JSON.stringify drops those keys).
func set(o *jsonx.Object, k string, v any) {
	if isUndef(v) {
		o.Delete(k)
		return
	}
	o.Set(k, v)
}

// toStr is String(v).
func toStr(v any) string {
	if isUndef(v) {
		return "undefined"
	}
	return jsonx.ToString(v)
}

// spread is {...v}: an object's own keys, an array's or a string's indexes.
func spread(v any) *jsonx.Object {
	out := jsonx.NewObject()
	switch x := v.(type) {
	case *jsonx.Object:
		if x != nil {
			return x.Clone()
		}
	case []any:
		for i, e := range x {
			out.Set(strconv.Itoa(i), e)
		}
	case string:
		for i, u := range utf16.Encode([]rune(x)) {
			out.Set(strconv.Itoa(i), string(utf16.Decode([]uint16{u})))
		}
	}
	return out
}

// assign is Object.assign(dst, spread(src)).
func assign(dst *jsonx.Object, src any) {
	s := spread(src)
	for _, k := range s.Keys() {
		dst.Set(k, s.Val(k))
	}
}

// str is v when it is a string.
func str(v any) (string, bool) {
	s, ok := v.(string)
	return s, ok
}

var relativeRE = regexp.MustCompile(`^\d+(s|m|h|d)$`)
var intervalRE = regexp.MustCompile(`^(\d+)(s|m|h|d)$`)

// isRelative is /^\d+(s|m|h|d)$/.test(v) (the regex coerces v to a string).
func isRelative(v any) bool {
	return relativeRE.MatchString(toStr(v))
}

// errTypeIntervalMatch is what interval.match throws on a non-string.
var errTypeIntervalMatch = errors.New("interval.match is not a function")

// parseInterval is cronService.parseInterval.
func parseInterval(v any) (float64, error) {
	s, ok := v.(string)
	if !ok {
		if nullish(v) {
			return 0, errors.New("Cannot read properties of " + jsNullish(v) + " (reading 'match')")
		}
		return 0, errTypeIntervalMatch
	}
	m := intervalRE.FindStringSubmatch(s)
	if m == nil {
		return 0, errors.New("Invalid interval: " + s)
	}
	n, _ := strconv.ParseFloat(m[1], 64) // parseInt of ASCII digits
	switch m[2] {
	case "s":
		return n * 1000, nil
	case "m":
		return n * 60 * 1000, nil
	case "h":
		return n * 60 * 60 * 1000, nil
	}
	return n * 24 * 60 * 60 * 1000, nil
}

func jsNullish(v any) string {
	if isUndef(v) {
		return "undefined"
	}
	return "null"
}

const maxTimerDelayMS = 2_147_483_647

// validateNativeInterval is liveIntervalPhases.validateNativeInterval.
func validateNativeInterval(ms float64) error {
	if ms != math.Trunc(ms) || math.Abs(ms) > 9007199254740991 || ms <= 0 || ms > maxTimerDelayMS {
		return errors.New("Interval must be a positive duration within the native timer limit")
	}
	return nil
}

func isoString(ms float64) (string, error) { return isodate.String(ms) }

func pad(n, w int) string {
	s := strconv.Itoa(n)
	for len(s) < w {
		s = "0" + s
	}
	return s
}

// nowISO is new Date().toISOString().
func nowISO(now time.Time) string {
	s, _ := isoString(float64(now.UnixMilli()))
	return s
}

// formatSeconds is cronService.formatSeconds.
func formatSeconds(seconds float64) string {
	s := math.Max(0, jsRound(seconds))
	if s < 60 {
		return jsonx.FormatNumber(s) + "s"
	}
	h := math.Floor(s / 3600)
	m := math.Floor(math.Mod(s, 3600) / 60)
	rest := math.Mod(s, 60)
	var b strings.Builder
	if h != 0 {
		b.WriteString(jsonx.FormatNumber(h) + "h")
	}
	if m != 0 {
		b.WriteString(jsonx.FormatNumber(m) + "m")
	}
	if rest != 0 {
		b.WriteString(jsonx.FormatNumber(rest) + "s")
	}
	if b.Len() == 0 {
		return "0s"
	}
	return b.String()
}

// jsRound is Math.round.
func jsRound(x float64) float64 {
	if math.IsNaN(x) || math.IsInf(x, 0) {
		return x
	}
	return math.Floor(x + 0.5)
}

// indent is JSON.stringify(v, null, 2).
func indent(v any) []byte {
	var b bytes.Buffer
	writeIndent(&b, v, "")
	return b.Bytes()
}

func writeIndent(b *bytes.Buffer, v any, ind string) {
	switch x := v.(type) {
	case *jsonx.Object:
		if x == nil {
			b.WriteString("null")
			return
		}
		keys := x.Keys()
		if len(keys) == 0 {
			b.WriteString("{}")
			return
		}
		inner := ind + "  "
		b.WriteString("{\n")
		for i, k := range keys {
			if i > 0 {
				b.WriteString(",\n")
			}
			b.WriteString(inner)
			b.Write(jsonx.Marshal(k))
			b.WriteString(": ")
			writeIndent(b, x.Val(k), inner)
		}
		b.WriteString("\n" + ind + "}")
	case []any:
		if len(x) == 0 {
			b.WriteString("[]")
			return
		}
		inner := ind + "  "
		b.WriteString("[\n")
		for i, e := range x {
			if i > 0 {
				b.WriteString(",\n")
			}
			b.WriteString(inner)
			writeIndent(b, e, inner)
		}
		b.WriteString("\n" + ind + "]")
	default:
		b.Write(jsonx.Marshal(x))
	}
}

// jsParseInt is parseInt(s) (radix 10) for a query value.
func jsParseInt(s string) (float64, bool) {
	s = jsonx.TrimJS(s)
	neg := false
	if s != "" && (s[0] == '+' || s[0] == '-') {
		neg = s[0] == '-'
		s = s[1:]
	}
	if len(s) >= 2 && s[0] == '0' && (s[1] == 'x' || s[1] == 'X') {
		h := s[2:]
		j := 0
		for j < len(h) && strings.ContainsRune("0123456789abcdefABCDEF", rune(h[j])) {
			j++
		}
		if j == 0 {
			return math.NaN(), false
		}
		n := 0.0
		for _, c := range h[:j] {
			d, _ := strconv.ParseInt(string(c), 16, 64)
			n = n*16 + float64(d)
		}
		if neg {
			n = -n
		}
		return n, true
	}
	i := 0
	for i < len(s) && s[i] >= '0' && s[i] <= '9' {
		i++
	}
	if i == 0 {
		return math.NaN(), false
	}
	n, _ := strconv.ParseFloat(s[:i], 64)
	if neg {
		n = -n
	}
	return n, true
}

// utf16Units is s as JS sees it.
func utf16Units(s string) []uint16 { return utf16.Encode([]rune(s)) }

func utf16Decode(u []uint16) []rune { return utf16.Decode(u) }

// DateParseISO is dateParseISO for other packages: Date.parse of an
// unambiguous ISO date-time; ok=false means V8 would have to decide.
func DateParseISO(s string) (float64, bool) { return dateParseISO(s) }

func dateParseISO(s string) (float64, bool) { return isodate.Parse(s) }

// ISOString is new Date(ms).toISOString().
func ISOString(ms float64) (string, error) { return isoString(ms) }
