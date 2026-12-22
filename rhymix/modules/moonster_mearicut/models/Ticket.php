<?php

namespace Rhymix\Modules\Moonster_mearicut\Models;

/**
 * 실행 버튼이 만드는 1회용 표. DB 에는 원문이 아니라 sha256 만 둔다
 */
class Ticket
{
	public static function create(int $member_srl): ?string
	{
		executeQuery('moonster_mearicut.deleteExpiredTickets', ['before' => date('YmdHis')]);
		// 회원 한 명에 살아 있는 표는 하나뿐
		executeQuery('moonster_mearicut.deleteMemberTickets', ['member_srl' => $member_srl]);

		$ticket = bin2hex(random_bytes(24));
		$output = executeQuery('moonster_mearicut.insertTicket', [
			'ticket_hash' => hash('sha256', $ticket),
			'member_srl' => $member_srl,
			'ip' => \RX_CLIENT_IP,
			'expire' => date('YmdHis', time() + Config::TICKET_TTL),
		]);
		return $output->toBool() ? $ticket : null;
	}

	/**
	 * 표를 써 버리고 회원 번호를 돌려준다. 같은 표가 동시에 두 번 오면 먼저 지운 쪽만 통과한다
	 */
	public static function consume(string $ticket): int
	{
		if (!preg_match('/^[0-9a-f]{48}$/', $ticket))
		{
			return 0;
		}
		$hash = hash('sha256', $ticket);
		$output = executeQuery('moonster_mearicut.getTicket', ['ticket_hash' => $hash]);
		if (!$output->toBool() || !is_object($output->data) || !isset($output->data->member_srl))
		{
			return 0;
		}
		$row = $output->data;
		$output = executeQuery('moonster_mearicut.deleteTicket', ['ticket_hash' => $hash]);
		if (!$output->toBool() || \Rhymix\Framework\DB::getInstance()->getAffectedRows() < 1)
		{
			return 0;
		}
		return $row->expire >= date('YmdHis') ? (int)$row->member_srl : 0;
	}
}
