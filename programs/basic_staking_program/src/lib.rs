use anchor_lang::prelude::*;

declare_id!("D8mmAzhwSdT9uwBULz5bhiLTWdaHtS7HhGvnT2BNV9ox");

// Points rate: 1 point per SOL per day (1 point per 1e9 lamports per 86400 seconds)
const POINTS_PER_SOL_PER_DAY: u64 = 1_000_000; // Using micro-points for precision
const LAMPORTS_PER_SOL: u64 = 1_000_000_000;
const SECONDS_PER_DAY: u64 = 86_400;

#[program]
pub mod basic_staking_program {
    use super::*;
    use anchor_lang::system_program::{transfer, Transfer};

    pub fn initialize(ctx: Context<Initialize>) -> Result<()> {
        let stake_account = &mut ctx.accounts.stake_data;
        stake_account.amount = 0;
        stake_account.total_points = 0;
        stake_account.last_ts = Clock::get()?.unix_timestamp;
        stake_account.staker = ctx.accounts.user.key();
        stake_account.bump = ctx.bumps.stake_data;

        msg!(
            "Stake account initialized for user: {}",
            stake_account.staker
        );
        Ok(())
    }

    pub fn stake(ctx: Context<Stake>, value: u64) -> Result<()> {
        let stake_account = &mut ctx.accounts.stake_data;

        if stake_account.amount == 0 {
            stake_account.last_ts = Clock::get()?.unix_timestamp;
        } else {
            update_points(stake_account, Clock::get()?.unix_timestamp)?;
        }

        let cpi_ctx = CpiContext::new(
            ctx.accounts.system_program.to_account_info(),
            Transfer {
                from: ctx.accounts.user.to_account_info(),
                to: stake_account.to_account_info(),
            },
        );

        transfer(cpi_ctx, value)?;
        stake_account.amount = stake_account
            .amount
            .checked_add(value)
            .ok_or(ProgramError::InvalidArgument)?;

        msg!("Stake successful: {} SOL staked", value);
        msg!("Total staked amount: {} SOL", stake_account.amount);
        Ok(())
    }

    pub fn unstake(ctx: Context<Unstake>, value: u64) -> Result<()> {
        let stake_account = &mut ctx.accounts.stake_data;
        require!(value <= stake_account.amount, UnstakeError::NotEnoughSol);

        let seeds = &[
            b"stake",
            ctx.accounts.user.to_account_info().key.as_ref(),
            &[ctx.bumps.stake_data],
        ];
        let signer_seeds = &[&seeds[..]];

        let cpi_ctx = CpiContext::new(
            ctx.accounts.system_program.to_account_info(),
            Transfer {
                from: stake_account.to_account_info(),
                to: ctx.accounts.user.to_account_info(),
            },
        )
        .with_signer(signer_seeds);

        transfer(cpi_ctx, value)?;
        stake_account.amount -= value;

        if stake_account.amount == 0 {
            stake_account.last_ts = 0;
        }
        Ok(())
    }

    pub fn check_points(ctx: Context<CheckPoints>) -> Result<()> {
        let stake_account = &mut ctx.accounts.stake_data;
        let current_time = Clock::get()?.unix_timestamp;

        update_points(stake_account, current_time)?;
        msg!("Total points available: {}", stake_account.total_points);
        Ok(())
    }

    pub fn claim_points(ctx: Context<ClaimPoints>) -> Result<()> {
        let stake_account = &mut ctx.accounts.stake_data;
        let current_time = Clock::get()?.unix_timestamp;

        update_points(stake_account, current_time)?;

        if stake_account.total_points == 0 {
            msg!("No points available to claim.");
            return Ok(());
        }

        msg!(
            "Claiming {} points for user: {}",
            stake_account.total_points,
            stake_account.staker
        );
        stake_account.total_points = 0;

        msg!("Points claimed successfully.");
        Ok(())
    }
}

fn update_points(pda_account: &mut Account<StakeData>, current_time: i64) -> Result<()> {
    let time_elapsed = current_time
        .checked_sub(pda_account.last_ts)
        .ok_or(StakeError::InvalidTimestamp)? as u64;

    if time_elapsed > 0 && pda_account.amount > 0 {
        let new_points = calculate_points_earned(pda_account.amount, time_elapsed)?;
        pda_account.total_points = pda_account
            .total_points
            .checked_add(new_points)
            .ok_or(StakeError::Overflow)?;
    }

    pda_account.last_ts = current_time;
    Ok(())
}

fn calculate_points_earned(staked_amount: u64, time_elapsed_seconds: u64) -> Result<u64> {
    // Points = (staked_amount_in_sol * time_in_days * points_per_sol_per_day)
    // Using micro-points for precision to avoid floating point
    let points = (staked_amount as u128)
        .checked_mul(time_elapsed_seconds as u128)
        .ok_or(StakeError::Overflow)?
        .checked_mul(POINTS_PER_SOL_PER_DAY as u128)
        .ok_or(StakeError::Overflow)?
        .checked_div(LAMPORTS_PER_SOL as u128)
        .ok_or(StakeError::Overflow)?
        .checked_div(SECONDS_PER_DAY as u128)
        .ok_or(StakeError::Overflow)?;

    Ok(points as u64)
}
#[derive(Accounts)]
pub struct Initialize<'info> {
    #[account(mut)]
    pub user: Signer<'info>,
    #[account(
        init,
        payer = user,
        space = 8 + StakeData::INIT_SPACE,
        seeds = [b"stake", user.key().as_ref()],
        bump
    )]
    pub stake_data: Account<'info, StakeData>,
    pub system_program: Program<'info, System>,
}

#[derive(Accounts)]
pub struct Stake<'info> {
    #[account(mut)]
    pub user: Signer<'info>,
    #[account(
        mut,
        seeds = [b"stake", user.key().as_ref()],
        bump
    )]
    pub stake_data: Account<'info, StakeData>,
    pub system_program: Program<'info, System>,
}

#[account]
#[derive(InitSpace)]
pub struct StakeData {
    pub staker: Pubkey,
    pub amount: u64,
    pub total_points: u64,
    pub last_ts: i64,
    pub bump: u8,
}

#[derive(Accounts)]
pub struct Unstake<'info> {
    #[account(mut)]
    pub user: Signer<'info>,
    #[account(
        mut,
        seeds = [b"stake", user.key().as_ref()],
        bump,
        has_one = staker @ UnstakeError::InvalidStaker,
        constraint = stake_data.amount >= 0 @ UnstakeError::NotEnoughSol
    )]
    pub stake_data: Account<'info, StakeData>,
    pub system_program: Program<'info, System>,
    pub staker: UncheckedAccount<'info>,
}

#[derive(Accounts)]
pub struct CheckPoints<'info> {
    #[account(mut)]
    pub user: Signer<'info>,
    #[account(
        mut,
        seeds = [b"stake", user.key().as_ref()],
        bump
    )]
    pub stake_data: Account<'info, StakeData>,
    pub system_program: Program<'info, System>,
}

#[derive(Accounts)]
pub struct ClaimPoints<'info> {
    #[account(mut)]
    pub user: Signer<'info>,
    #[account(
        mut,
        seeds = [b"stake", user.key().as_ref()],
        bump
    )]
    pub stake_data: Account<'info, StakeData>,
    pub system_program: Program<'info, System>,
}

#[error_code]
pub enum UnstakeError {
    #[msg("You have not staked this much sol")]
    NotEnoughSol,
    #[msg("Cannot close account")]
    CannotCloseAccount,
    #[msg("Invalid staker")]
    InvalidStaker,
}

#[error_code]
pub enum StakeError {
    #[msg("Invalid timestamp")]
    InvalidTimestamp,
    #[msg("Calculation overflow")]
    Overflow,
}
