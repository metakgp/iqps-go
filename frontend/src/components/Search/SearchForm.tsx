import { FaSearch } from "react-icons/fa";
import { IoLink } from "react-icons/io5";

import './search_form.scss';
import { FormEvent, useEffect, useMemo, useState } from "react";
import { Exam, ISearchResult } from "../../types/question_paper";
import { copyLink } from "../../utils/copyLink";
import { makeRequest } from "../../utils/backend";
import { getCourseSuggestions, ICourseSuggestion } from "../../utils/courseSearch";
import SearchResults from "./SearchResults";
import { CheckboxGroup, ISuggestion, SuggestionTextInput } from "../Common/Form";

function CourseSearchForm() {
	const currentURL = new URL(window.location.toString());

	const [query, setQuery] = useState<string>(
		currentURL.searchParams.get('query') ??
		currentURL.searchParams.get('course') ?? // `course` was previously used, keeping for backwards compatibility
		''
	);
	const [examFilter, setExamFilter] = useState<Exam[]>(
		(currentURL.searchParams.get('exam') ?? 'midsem,endsem,ct')
			.split(',') as Exam[]
	);

	const [searchResults, setSearchResults] = useState<ISearchResult[]>([]);
	const [success, setSuccess] = useState<boolean>(false);
	const [awaitingResponse, setAwaitingResponse] = useState<boolean>(false);
	const [msg, setMsg] = useState<string>('Search for something.');

	const suggestions: ISuggestion<ICourseSuggestion>[] = useMemo(() => {
		if (query.trim().length < 2) return [];
		return getCourseSuggestions(query, 6).map((course) => ({
			displayValue: `${course.name} (${course.code})`,
			context: course,
		}));
	}, [query]);

	const fetchResults = async (overrideQuery?: string) => {
		const activeQuery = (overrideQuery ?? query).trim();
		if (!awaitingResponse) {
			if (activeQuery === '') return;

			setAwaitingResponse(true);
			const response = await makeRequest('search', 'get', { query: activeQuery, exam: examFilter.join(',') });

			if (response.status === 'success') {
				const data: ISearchResult[] = response.data;

				setSearchResults(data); // Handle the response data

				// Show a message if no results are found
				if (data.length === 0) {
					setSuccess(false);
					setMsg("No results found. Try another query.");
				} else {
					setSuccess(true);
					setMsg("");
				}

				setAwaitingResponse(false);
			} else {
				setSuccess(false);
				setAwaitingResponse(false);
				setMsg("Error fetching data. Please try again later.");

				console.error("Error fetching data:", response.message);
			}
		}
	}

	const updateUrl = (activeQuery: string) => {
		const url = new URL(window.location.toString());
		url.searchParams.set('query', activeQuery);
		url.searchParams.set('exam', examFilter.join(','));

		window.history.replaceState(window.history.state, "", url);
	}

	const handleSubmit = async (event: FormEvent<HTMLFormElement>) => {
		event.preventDefault(); // Prevent the default form submit action
		await fetchResults(); // Search the query
		updateUrl(query.trim());
	}

	const handleSuggestionSelect = async (sugg: ISuggestion<ICourseSuggestion>) => {
		const selectedQuery = sugg.context.code;
		setQuery(selectedQuery);
		await fetchResults(selectedQuery);
		updateUrl(selectedQuery);
	}

	// Load results if the link has a query
	useEffect(() => {
		if (query !== '') {
			fetchResults();
		}
	}, [])

	return <div className="search-form">
		<form onSubmit={handleSubmit}>
			<div>
				<label htmlFor="course">Course Name or Code:</label>
				<SuggestionTextInput
					asForm={false}
					submitRawOnEnter={true}
					value={query}
					suggestions={suggestions}
					placeholder="e.g. intro to ai, operating systems, CS21203"
					onValueChange={setQuery}
					onSuggestionSelect={handleSuggestionSelect}
					inputProps={{
						id: "course",
						autoFocus: true,
					}}
				/>
			</div>
			<div className="exam-checkbox-group">
				<label htmlFor="exam">Exam:</label>
				<CheckboxGroup<Exam>
					values={examFilter}
					options={[
						{label: 'Midsem', value: 'midsem'},
						{label: 'Endsem', value: 'endsem'},
						{label: 'Class Test', value: 'ct'},
					]}
					onSelect={(value, checked) => setExamFilter((currentValues) => {
						if (checked) return [...currentValues, value];
						else return currentValues.filter((val) => val !== value);
					})}
				/>
			</div>
			<div className="search-form-btns">
				<button className="icon-btn" type="submit" disabled={awaitingResponse}>
					Search <FaSearch />
				</button>
				<button className="icon-btn" onClick={(e) => copyLink(e, window.location.toString())} disabled={awaitingResponse || !success}>
					Share Results <IoLink />
				</button>
			</div>
		</form>
		<SearchResults
			awaitingResults={awaitingResponse}
			success={success}
			msg={msg}
			results={searchResults}
		/>
	</div>;
}

export default CourseSearchForm;
