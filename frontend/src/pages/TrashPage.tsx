import { useEffect, useState } from "react";
import { useAuthContext } from "../utils/auth";
import { makeRequest } from "../utils/backend";
import { IAdminDashboardQP } from "../types/question_paper";

import "./styles/trash_page.scss";
import Spinner from "../components/Spinner/Spinner";
import toast from "react-hot-toast";
import {
	FaFilePdf,
	FaRegSquare,
	FaRegSquareCheck,
	FaTrash,
	FaX,
} from "react-icons/fa6";
import { FaTrashRestore } from "react-icons/fa";

function TrashPage() {
	const { jwt } = useAuthContext();
	const [trashPapers, setTrashPapers] = useState<IAdminDashboardQP[]>([]);
	const [awaitingResponse, setAwaitingResponse] = useState(true);
	const [selectedIds, setSelectedIds] = useState<number[]>([]);
	const [pendingAction, setPendingAction] = useState<
		"restore" | "delete" | null
	>(null);
	const visiblePapers = trashPapers.slice(0, 40);
	const allSelected =
		visiblePapers.length > 0 && selectedIds.length === visiblePapers.length;

	useEffect(() => {
		let active = true;

		const fetchTrashedPapers = async () => {
			const papers = await makeRequest("trash", "get", null, jwt);
			if (!active) return;

			if (papers.status === "success") {
				setTrashPapers(papers.data);
			} else {
				toast.error(`Unable to load trash: ${papers.message}`);
			}
			setAwaitingResponse(false);
		};

		fetchTrashedPapers();
		return () => {
			active = false;
		};
	}, [jwt]);

	const handleRestore = async () => {
		setPendingAction("restore");
		const response = await makeRequest(
			"restore",
			"post",
			{ ids: selectedIds },
			jwt,
		);

		if (response.status === "success") {
			// Each requested paper was either restored or already out of the trash.
			setTrashPapers((papers) =>
				papers.filter((paper) => !selectedIds.includes(paper.id)),
			);
			setSelectedIds([]);

			if (response.data.length > 0) {
				toast.success(response.message);
			} else {
				toast.error(response.message);
			}
		} else {
			toast.error(
				`Restore error: ${response.message} (${response.status_code})`,
			);
		}

		setPendingAction(null);
	};

	const handleDelete = () => {
		setPendingAction("delete");
		const deleteInterval = 8;
		const deleteTimeout = setTimeout(async () => {
			toast.loading("Deleting selected papers…", { id: toastId });
			const response = await makeRequest(
				"harddelete",
				"post",
				{ ids: selectedIds },
				jwt,
			);

			if (response.status === "success") {
				toast.success(response.message, { id: toastId });

				setTrashPapers((papers) => {
					return papers.filter(
						(qp) =>
							response.data.filter(
								(p) => p.status === "success" && p.id == qp.id,
							).length === 0,
					);
				});
				setSelectedIds([]);
			} else {
				toast.error(
					`Delete error: ${response.message} (${response.status_code})`,
					{ id: toastId },
				);
			}
			setPendingAction(null);
		}, deleteInterval * 1000);

		const onAbort = () => {
			clearTimeout(deleteTimeout);

			toast.success("Aborted paper deletion.", { id: toastId });
			setSelectedIds([]);
			setPendingAction(null);
		};

		const toastId = toast.loading(
			<div className="delete-toast">
				<p>Deleting selected {selectedIds.length} papers</p>
				<button onClick={onAbort}>
					<FaX />
					Cancel
				</button>
			</div>,
			{ duration: (deleteInterval + 1) * 1000 },
		);
	};

	return (
		<div id="trash-page">
			<div className="dashboard-container">
				{awaitingResponse ? (
					<Spinner />
				) : (
					<>
						<div className="side-panel">
							<p>
								<b>Trashed papers</b>: {trashPapers.length}
							</p>
						</div>
						<div className="papers-panel">
							{trashPapers.length === 0 ? (
								<p>No papers in trash.</p>
							) : (
								<>
									<div className="actions">
										<div className="select-all">
											<button
												className="btn"
												aria-label="Select all displayed papers"
												aria-pressed={allSelected}
												disabled={pendingAction !== null}
												onClick={() =>
													setSelectedIds(
														allSelected
															? []
															: visiblePapers.map((paper) => paper.id),
													)
												}
											>
												{allSelected ? (
													<FaRegSquareCheck size="1.2em" />
												) : (
													<FaRegSquare size="1.2em" />
												)}
											</button>
											Select All
										</div>

										<div>
											<button
												className="btn icon-btn filled"
												onClick={handleRestore}
												disabled={
													selectedIds.length === 0 || pendingAction !== null
												}
											>
												<FaTrashRestore />
												{pendingAction === "restore" ? "Restoring…" : "Restore"}
											</button>
										</div>

										<div>
											<button
												className="btn icon-btn filled delete"
												onClick={handleDelete}
												disabled={
													selectedIds.length === 0 || pendingAction !== null
												}
											>
												<FaTrash />
												Delete Forever
											</button>
										</div>
									</div>
									<div className="papers-list">
										{visiblePapers.map((paper) => (
											<div key={paper.id}>
												<div className="trash-paper">
													<button
														className="btn"
														aria-label={`Select ${paper.course_name || `paper ${paper.id}`}`}
														aria-pressed={selectedIds.includes(paper.id)}
														disabled={pendingAction !== null}
														onClick={() => {
															setSelectedIds((prev) => {
																if (prev.includes(paper.id))
																	return prev.filter((id) => id != paper.id);
																else return [...prev, paper.id];
															});
														}}
													>
														{selectedIds.includes(paper.id) ? (
															<FaRegSquareCheck size="1.2em" />
														) : (
															<FaRegSquare size="1.2em" />
														)}
													</button>
													<div className="course">
														{paper.course_name}{" "}
														{paper.course_code ? `(${paper.course_code})` : ""}
													</div>
													<div className="pills">
														{paper.year && (
															<div className="pill">{paper.year}</div>
														)}
														{paper.exam && (
															<div className="pill">{paper.exam}</div>
														)}
														{paper.semester && (
															<div className="pill">{paper.semester}</div>
														)}
														{paper.note !== "" && (
															<div className="pill">{paper.note}</div>
														)}
													</div>
													<a
														className="btn"
														href={paper.filelink}
														target="_blank"
													>
														<FaFilePdf size="1.2em" />
													</a>
												</div>
											</div>
										))}
									</div>
								</>
							)}
						</div>
					</>
				)}
			</div>
		</div>
	);
}

export default TrashPage;
