import COURSE_CODE_MAP from "../data/courses.json";

export interface ICourseSuggestion {
	code: string;
	name: string;
}

interface IIndexedCourse extends ICourseSuggestion {
	codeLower: string;
	tokens: string[];
}

const INDEXED_COURSES: IIndexedCourse[] = Object.entries(COURSE_CODE_MAP).map(
	([code, name]) => ({
		code,
		name,
		codeLower: code.toLowerCase(),
		tokens: name.toLowerCase().split(/[^a-z0-9]+/).filter(Boolean),
	}),
);

const STOP_WORDS = new Set([
	"to",
	"of",
	"the",
	"and",
	"in",
	"for",
	"a",
	"an",
	"on",
	"with",
]);

function levenshtein(a: string, b: string): number {
	if (a === b) return 0;
	if (a.length === 0) return b.length;
	if (b.length === 0) return a.length;

	let prev = Array.from({ length: b.length + 1 }, (_, i) => i);
	let curr = new Array<number>(b.length + 1);

	for (let i = 1; i <= a.length; i++) {
		curr[0] = i;
		for (let j = 1; j <= b.length; j++) {
			const cost = a[i - 1] === b[j - 1] ? 0 : 1;
			curr[j] = Math.min(curr[j - 1] + 1, prev[j] + 1, prev[j - 1] + cost);
		}
		[prev, curr] = [curr, prev];
	}

	return prev[b.length];
}

function matchesAcronym(queryToken: string, courseTokens: string[]): boolean {
	if (queryToken.length < 2 || queryToken.length > 4) return false;
	if (courseTokens.length < queryToken.length) return false;

	for (let i = 0; i <= courseTokens.length - queryToken.length; i++) {
		let acronym = "";
		for (let k = 0; k < queryToken.length; k++) {
			acronym += courseTokens[i + k][0];
		}
		if (acronym === queryToken) return true;
	}

	return false;
}

function scoreToken(queryToken: string, course: IIndexedCourse): number {
	if (course.codeLower === queryToken) return 1.0;

	let best = course.codeLower.startsWith(queryToken) ? 0.84 : 0;
	const maxDist = queryToken.length >= 8 ? 2 : queryToken.length >= 5 ? 1 : 0;

	for (const word of course.tokens) {
		if (word === queryToken) return 1.0;
		if (word.startsWith(queryToken)) {
			best = Math.max(best, 0.88 + 0.1 * (queryToken.length / word.length));
			continue;
		}
		if (maxDist > 0) {
			if (Math.abs(word.length - queryToken.length) <= maxDist) {
				const dist = levenshtein(queryToken, word);
				if (dist <= maxDist) {
					best = Math.max(best, 0.72 - 0.15 * (dist / word.length));
					continue;
				}
			}
			if (word.length > queryToken.length) {
				const prefixDist = levenshtein(
					queryToken,
					word.slice(0, queryToken.length),
				);
				if (prefixDist <= 1) {
					best = Math.max(best, 0.65);
				}
			}
		}
	}

	if (best === 0 && matchesAcronym(queryToken, course.tokens)) {
		return 0.82;
	}

	return best;
}

export function getCourseSuggestions(
	query: string,
	limit = 6,
): ICourseSuggestion[] {
	const rawTokens = query
		.trim()
		.toLowerCase()
		.split(/[^a-z0-9]+/)
		.filter(Boolean);

	if (rawTokens.length === 0) return [];

	const coreTokens = rawTokens.filter((token) => !STOP_WORDS.has(token));
	const queryTokens = coreTokens.length > 0 ? coreTokens : rawTokens;
	const matches: { course: IIndexedCourse; score: number }[] = [];

	for (const course of INDEXED_COURSES) {
		let total = 0;
		let allMatched = true;

		for (const token of queryTokens) {
			const score = scoreToken(token, course);
			if (score === 0) {
				allMatched = false;
				break;
			}
			total += score;
		}

		if (!allMatched) continue;

		let stopWordBonus = 0;
		for (const token of rawTokens) {
			if (STOP_WORDS.has(token) && course.tokens.includes(token)) {
				stopWordBonus += 0.03;
			}
		}

		const score =
			total / queryTokens.length + stopWordBonus - course.tokens.length * 0.005;
		matches.push({ course, score });
	}

	matches.sort((a, b) => b.score - a.score);
	return matches.slice(0, limit).map(({ course }) => ({
		code: course.code,
		name: course.name,
	}));
}
