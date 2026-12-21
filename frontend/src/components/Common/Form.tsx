import { FaChevronDown, FaChevronUp } from 'react-icons/fa6';

import './styles/form.scss';
import { useRef, useState } from 'react';
import useClickOutside from '../../utils/Hooks/useClickOutside';

interface IFormGroupProps {
	label: string;
	children: React.ReactNode;
	validationError?: string | null;
}
export function FormGroup(props: IFormGroupProps) {
	return <div className="form-group">
		<label>{props.label}</label>
		<div>
			{props.children}
			{props.validationError && (
				<p className="error-msg">
					{props.validationError}
				</p>
			)}
		</div>
	</div>
}

interface IRadioGroupProps<T> {
	value: T;
	options: {
		label: string;
		value: T;
	}[];
	onSelect: (value: T) => void;
}
export function RadioGroup<T>(props: IRadioGroupProps<T>) {
	return <div className="radio-group">
		{
			props.options.map(({ label, value }, i) => {
				return <label key={i}>
					<input
						type="radio"
						checked={props.value === value}
						onChange={(e) => e.currentTarget.checked && props.onSelect(value)}
					/>
					{label}
				</label>
			})
		}
	</div>
}

interface ICheckboxGroupProps<T> {
	values: T[];
	options: {
		label: string;
		value: T;
	}[];
	onSelect: (value: T, checked: boolean) => void;
}
export function CheckboxGroup<T>(props: ICheckboxGroupProps<T>) {
	return <div className="checkbox-group">
		{
			props.options.map(({ label, value }, i) => {
				return <label key={i}>
					<input
						type="checkbox"
						checked={props.values.includes(value)}
						onChange={(e) => props.onSelect(value, e.currentTarget.checked)}
					/>
					{label}
				</label>
			})
		}
	</div>
}


interface ISelectProps {
	value: React.SelectHTMLAttributes<HTMLSelectElement>['value'];
	onInput: React.FormEventHandler<HTMLSelectElement>;
	options: { value: string; title: string }[];
	id?: string;
	required?: boolean;
}
export function Select(props: ISelectProps) {
	return <div className="select-wrapper">
		<select
			value={props.value}
			onInput={props.onInput}
			id={props.id}
			required={props.required}
			className="select"
		>
			{props.options.map(({ value, title }, i) => <option key={i} value={value}>{title}</option>)}
		</select>
	</div>;
}

interface INumberInputProps extends React.InputHTMLAttributes<HTMLInputElement> {
	value: number;
	// Displays letters A-Z instead of numbers and restricts the value to their ASCII character codes
	alphabetical?: boolean;
	setValue: (x: number) => void;
}
export function NumberInput(props: INumberInputProps) {
	const clampAlphabet = (num: number) => {
		return Math.max('A'.charCodeAt(0), Math.min('Z'.charCodeAt(0), num));
	}

	const alphabeticalInput = props.alphabetical ?? false;

	const getClickHandler = (change: number) => {
		return (e: React.MouseEvent<HTMLButtonElement>) => {
			e.preventDefault();
			let newValue = props.value + change;

			if (alphabeticalInput) newValue = clampAlphabet(newValue);

			props.setValue(isNaN(newValue) ? 1 : newValue);
		}
	}

	return <div className="number-input">
		<input
			{...props}
			type={alphabeticalInput ? 'text' : 'number'}
			value={alphabeticalInput ? String.fromCharCode(props.value) : props.value}
			onChange={(e) => {
				e.preventDefault();

				if (alphabeticalInput) {
					const charCode = e.target.value.toUpperCase().charCodeAt(0);

					props.setValue(isNaN(charCode) ? 'A'.charCodeAt(0) : clampAlphabet(charCode));
				}
				else {
					props.setValue(parseInt(e.target.value));
				}
			}}
		/>
		<div className="number-input-controls">
			<button className="btn inc" onClick={getClickHandler(1)}><FaChevronUp size="0.7rem" /></button>
			<button className="btn dec" onClick={getClickHandler(-1)}><FaChevronDown size="0.7rem" /></button>
		</div>
	</div>
}

export interface ISuggestion<T> {
	displayValue: string;
	context: T;
}
interface ISuggestionTextInputProps<T> {
	value: string;
	suggestions: ISuggestion<T>[];
	placeholder?: string;
	onSuggestionSelect?: (sugg: ISuggestion<T>) => void;
	onValueChange: (newValue: string) => void;
	inputProps?: React.InputHTMLAttributes<HTMLInputElement>;
	asForm?: boolean;
	submitRawOnEnter?: boolean;
}
export function SuggestionTextInput<T>(props: ISuggestionTextInputProps<T>) {
	const asForm = props.asForm ?? true;
	const [suggShown, setSuggShown] = useState<boolean>(false);
	const [selectedSugg, setSelectedSugg] = useState<number>(props.submitRawOnEnter ? -1 : 0);
	const containerRef = useRef<HTMLDivElement>(null);
	const formRef = useRef<HTMLFormElement>(null);
	useClickOutside(asForm ? formRef : containerRef, () => {
		setSuggShown(false);
	})

	const selectSuggestion = (sugg: ISuggestion<T>) => {
		if (props.onSuggestionSelect) {
			props.onSuggestionSelect(sugg);
		} else {
			props.onValueChange(sugg.displayValue);
		}
		setSuggShown(false);
		setSelectedSugg(props.submitRawOnEnter ? -1 : 0);
	}

	const handleSubmit: React.FormEventHandler<HTMLFormElement> = (e) => {
		e.preventDefault();

		if (selectedSugg >= 0 && selectedSugg < props.suggestions.length) {
			selectSuggestion(props.suggestions[selectedSugg]);
		}
	}

	const handleInput: React.FormEventHandler<HTMLInputElement> = (e) => {
		e.preventDefault();
		setSuggShown(true);
		setSelectedSugg(props.submitRawOnEnter ? -1 : 0);
		props.onValueChange(e.currentTarget.value);
	}

	const handleKeyDown: React.KeyboardEventHandler<HTMLElement> = (e) => {
		if (e.key === 'ArrowDown') {
			e.preventDefault();
			setSuggShown(true);
			setSelectedSugg((currentValue) => {
				return Math.min(props.suggestions.length - 1, currentValue + 1);
			})
		} else if (e.key === 'ArrowUp') {
			e.preventDefault();
			setSelectedSugg((currentValue) => {
				return Math.max(props.submitRawOnEnter ? -1 : 0, currentValue - 1);
			})
		} else if (e.key === 'Escape') {
			setSuggShown(false);
			setSelectedSugg(props.submitRawOnEnter ? -1 : 0);
		} else if (e.key === 'Enter') {
			if (suggShown && selectedSugg >= 0 && selectedSugg < props.suggestions.length) {
				e.preventDefault();
				selectSuggestion(props.suggestions[selectedSugg]);
			} else if (asForm) {
				e.preventDefault();
			} else {
				setSuggShown(false);
			}
		}
	}

	const content = <>
		<input
			{...(props.inputProps ?? {})}
			type="text"
			className="sugg-text-input"
			value={props.value}
			onInput={handleInput}
			onFocus={() => {
				setSuggShown(true);
			}}
			aria-autocomplete="list"
			aria-expanded={suggShown && props.suggestions.length > 0}
			autoComplete="off"
			placeholder={props.placeholder}
		/>
		<div
			className={`suggestions ${(suggShown && props.suggestions.length > 0) ? '' : 'hidden'}`}
			role="listbox"
		>
			{props.suggestions.map((sugg, i) => (
				<button
					type="button"
					key={`${sugg.displayValue}-${i}`}
					role="option"
					aria-selected={i === selectedSugg}
					className={`suggestion ${i === selectedSugg ? 'selected' : ''}`}
					onClick={(e) => {
						e.preventDefault();
						e.stopPropagation();

						selectSuggestion(sugg);
					}}
				>
					{sugg.displayValue}
				</button>
			))}
		</div>
	</>;

	if (asForm) {
		return <form
			ref={formRef}
			className="sugg-text-form"
			onSubmit={handleSubmit}
			onKeyDown={handleKeyDown}
		>
			{content}
		</form>;
	}

	return <div
		ref={containerRef}
		className="sugg-text-form"
		onKeyDown={handleKeyDown}
	>
		{content}
	</div>;
}
