import { useEffect, useState } from 'react';
import { IEndpointTypes } from '../../types/backend';
import { IQuestionPaper, ISearchResult } from '../../types/question_paper';
import { makeRequest } from '../backend';
import { validateCourseCode, validateExam, validateSemester, validateYear } from '../validateInput';

/**
 * Builds the `/similar-public` request from a paper's details, using the same rules as the
 * admin "Similar Papers" panel: the course code is required, and the year, exam and semester
 * are only used when they are valid (a generic `ct` is skipped so any class test matches).
 */
export function getSimilarityRequest(qp: IQuestionPaper): IEndpointTypes['similar-public']['request'] | null {
  if (!validateCourseCode(qp.course_code)) return null;

  const request: IEndpointTypes['similar-public']['request'] = { course_code: qp.course_code };
  if (validateYear(qp.year)) request.year = qp.year;
  if (validateExam(qp.exam) && qp.exam !== '' && qp.exam !== 'ct') request.exam = qp.exam;
  if (validateSemester(qp.semester)) request.semester = qp.semester;

  return request;
}

/**
 * Returns approved papers already on IQPS that match the given details (debounced).
 * Pass `null` to skip the check. Errors are ignored: this is only a hint and must never block an upload.
 */
function useSimilarPapers(qp: IQuestionPaper | null, delay = 600): ISearchResult[] {
  const [similarPapers, setSimilarPapers] = useState<ISearchResult[]>([]);
  const request = qp === null ? null : getSimilarityRequest(qp);
  // A string key, so the effect only re-runs when the details actually change
  const requestKey = request === null ? null : JSON.stringify(request);

  useEffect(() => {
    // Clear the previous result first, so a warning for old details is never shown for new ones
    setSimilarPapers([]);
    if (requestKey === null) return;
    const request: IEndpointTypes['similar-public']['request'] = JSON.parse(requestKey);

    let cancelled = false;
    const timeout = setTimeout(async () => {
      const response = await makeRequest('similar-public', 'get', request);
      if (cancelled) return;
      setSimilarPapers(response.status === 'success' ? response.data : []);
    }, delay);

    return () => {
      cancelled = true;
      clearTimeout(timeout);
    };
  }, [requestKey, delay]);

  return similarPapers;
}

export default useSimilarPapers;
